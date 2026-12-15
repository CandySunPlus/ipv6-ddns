"""Run only on reviewed staging with the temporary Developer ID keychain."""
import os
import plistlib
import re
import subprocess
import sys
from pathlib import Path


def sign(outer, identity, keychain, team, run=subprocess.check_output):
    if not re.fullmatch(r"[A-Z0-9]{10}", team):
        raise ValueError("Team ID")
    helpers = outer / "Contents/Helpers"
    if {p.name for p in helpers.iterdir()} != {"TailRemote.app", "DDNSGateway.app"}:
        raise ValueError("Unexpected helper")
    common = ["codesign", "--force", "--keychain", keychain, "--sign", identity,
              "--options", "runtime", "--timestamp"]
    trust = ('anchor apple generic and certificate 1[field.1.2.840.113635.100.6.2.6] exists '
             'and certificate leaf[field.1.2.840.113635.100.6.1.13] exists '
             f'and certificate leaf[subject.OU] = "{team}"')
    for exe, bid in [("TailRemote", "com.reddawn.tailremote"), ("DDNSGateway", "com.ipv6ddns.gateway")]:
        app = helpers / (exe + ".app")
        if app.resolve() != app.absolute():
            raise ValueError("Indirect bundle path")
        contents = app / "Contents"
        main = contents / "MacOS" / exe
        for p in app.rglob("*"):
            if not p.resolve(strict=True).is_relative_to(app.resolve()):
                raise ValueError("External symlink")
        info = plistlib.loads((contents / "Info.plist").read_bytes())
        if (info["CFBundleIdentifier"], info["CFBundleExecutable"], info["LSUIElement"]) != (bid, exe, True):
            raise ValueError("Helper identity")
        if not main.is_file() or main.is_symlink() or (contents / "Library").exists():
            raise ValueError("Unexpected layout")
        for p in sorted(app.rglob("*"), key=lambda p: -len(p.parts)):
            if p.is_symlink() or p == main:
                continue
            framework = p.is_dir() and p.suffix == ".framework"
            if framework or (p.is_file() and b"Mach-O" in run(["file", "-b", str(p)])):
                if exe != "DDNSGateway" or not p.is_relative_to(contents / "Frameworks"):
                    raise ValueError("Unexpected nested code")
                run(common + [str(p)])
                run(["codesign", "--verify", "--strict", "-R=" + trust, str(p)])
        req = f'identifier "{bid}" and ' + trust
        run(common + ["--identifier", bid, "-r=designated => " + req, str(app)])
        for p in (app, main):
            run(["codesign", "--verify", "--strict", "--deep", "-R=" + req, str(p)])
        dr = run(["codesign", "-dr", "-", str(app)], stderr=subprocess.STDOUT).decode()
        if not any("designated =>" in line and team in line and bid in line for line in dr.splitlines()):
            raise ValueError("Designated requirement mismatch")
        print(bid, "verified")


if __name__ == "__main__":
    sign(Path(sys.argv[1]).absolute(), *sys.argv[2:], os.environ["APPLE_TEAM_ID"])
