"""Sign a disposable copy with a caller-selected, existing local test identity only."""
import argparse
import hashlib
import os
import plistlib
from pathlib import Path
import re
import runpy
import subprocess
import tempfile


def plan(root):
    helpers = root / "Contents/Helpers"
    gate = helpers / "DDNSGateway.app"
    framework = gate / "Contents/Frameworks"
    for path in sorted(framework.rglob("*"), key=lambda p: -len(p.parts)):
        if path.is_symlink():
            continue
        if (path.is_dir() and path.suffix == ".framework") or (
                path.is_file() and b"Mach-O" in subprocess.check_output(["file", "-b", path])):
            yield path, None
    yield helpers / "TailRemote.app", "com.reddawn.tailremote"
    yield gate, "com.ipv6ddns.gateway"
    yield root, "com.ipv6ddns.app"


GATEWAY = "com.ipv6ddns.gateway"
LOCAL_LIBRARY_EXCEPTION = "com.apple.security.cs.disable-library-validation"


def local_entitlements(bid, compat):
    return {LOCAL_LIBRARY_EXCEPTION: True} if compat and bid == GATEWAY else {}


def read_entitlements(target):
    raw = subprocess.check_output(["codesign", "-d", "--xml", "--entitlements", "-", target])
    return plistlib.loads(raw) if raw else {}


def smoke(binary):
    # No inherited keychain variables, user settings, session pipe or network.
    with tempfile.TemporaryDirectory() as d:
        result = subprocess.run([str(binary), "--self-test"], cwd=d,
                                env={"PATH": "/usr/bin:/bin", "HOME": d, "TMPDIR": d},
                                stdin=subprocess.DEVNULL, stdout=subprocess.PIPE, timeout=20)
    if result.returncode or result.stdout != b"DDNSGateway self-test OK\n":
        raise SystemExit("Gateway runtime smoke failed. Do not install this test build.")
    print("DDNSGateway self-test OK")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--test-keychain", required=True, type=Path)
    parser.add_argument("--test-cert-der", required=True, type=Path)
    parser.add_argument("--sha256", required=True)
    parser.add_argument("--local-gateway-compat", action="store_true",
                        help="Local self-signed gateway only: allow libraries without an Apple Team ID. "
                             "Use only with a reviewed, protected test copy; never distribute.")
    args = parser.parse_args()
    if os.geteuid() == 0 or os.getenv("CI"):
        raise SystemExit("Local non-root test only")
    cert = args.test_cert_der.read_bytes()
    if hashlib.sha256(cert).hexdigest() != args.sha256.lower():
        raise SystemExit("Wrong test certificate fingerprint")
    info = subprocess.check_output(["openssl", "x509", "-inform", "DER", "-noout",
                                    "-subject", "-issuer", "-checkend", "0"], input=cert).decode()
    names = [re.sub(r"^(subject|issuer)\s*=\s*", "", line)
             for line in info.splitlines() if line.startswith(("subject", "issuer"))]
    if len(names) != 2 or names[0] != names[1] or "Developer ID" in info:
        raise SystemExit("Expected a self-issued test certificate")
    # codesign selects identities by SHA-1. Verify the actual leaf by SHA-256 too.
    identity = hashlib.sha1(cert).hexdigest().upper()
    check = runpy.run_path(str(Path(__file__).with_name("check-stage.py")))["check"]
    src = Path("dist/IPv6 DDNS.app").resolve(strict=True)
    check("mac", src)
    work = Path(tempfile.mkdtemp(prefix="local-test-", dir=src.parent))
    root = work / src.name
    subprocess.run(["ditto", src, root], check=True)
    check("mac", root)
    if args.local_gateway_compat:
        print("LOCAL ONLY: gateway library validation exception. Never distribute this copy.")
    for target, bid in plan(root):
        req = f'certificate leaf = H"{identity}"'
        options = []
        if bid:
            req = f'identifier "{bid}" and ' + req
            options = ["--identifier", bid, "-r=designated => " + req]
        expected = local_entitlements(bid, args.local_gateway_compat)
        if expected:
            policy = work / "local-gateway.plist"
            policy.write_bytes(plistlib.dumps(expected))
            options.extend(["--entitlements", str(policy)])
        subprocess.run(["codesign", "--force", "--options", "runtime", "--timestamp=none",
                        "--keychain", args.test_keychain.resolve(strict=True), "--sign", identity,
                        *options, target], check=True)
        subprocess.run(["codesign", "--verify", "--deep", "--strict", "-R=" + req, target], check=True)
        with tempfile.TemporaryDirectory() as d:
            prefix = str(Path(d) / "cert")
            subprocess.run(["codesign", "-d", "--extract-certificates=" + prefix, target], check=True)
            if Path(prefix + "0").read_bytes() != cert:
                raise SystemExit("Wrong signer")
        if bid:
            if read_entitlements(target) != expected:
                raise SystemExit("Unexpected local test entitlements")
            dr = subprocess.check_output(["codesign", "-dr", "-", target], stderr=subprocess.STDOUT)
            if bid.encode() not in dr or identity.encode() not in dr.upper():
                raise SystemExit("Unexpected designated requirement")
    smoke(root / "Contents/Helpers/DDNSGateway.app/Contents/MacOS/DDNSGateway")
    print("Verified local test only. No distribution or Gatekeeper approval:", root)


if __name__ == "__main__":
    main()
