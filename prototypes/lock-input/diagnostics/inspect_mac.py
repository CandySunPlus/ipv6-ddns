"""Static, non-authorizing macOS diagnostics. No registration or app launch."""
import argparse
import json
import os
from pathlib import Path
import plistlib
import re
import subprocess
import sys

DEVELOPER_ID = ("anchor apple generic and certificate 1[field.1.2.840.113635.100.6.2.6] exists "
                "and certificate leaf[field.1.2.840.113635.100.6.1.13] exists")


def code(path, *options):
    return subprocess.run(["/usr/bin/codesign", *options, str(path)],
                          env={"PATH": "/usr/bin:/bin", "LC_ALL": "C"},
                          stdin=subprocess.DEVNULL, capture_output=True, timeout=25)


def inspect(path, expected_id):
    verify = ("--verify", "--strict", "--all-architectures")
    if code(path, *verify).returncode:
        return {"signature": "not_verified"}, None
    display = code(path, "-dvvv")
    if display.returncode:
        return {"signature": "unreadable"}, None
    details = display.stderr.decode("utf-8", errors="replace")
    team = re.search(r"^TeamIdentifier=([A-Z0-9]{10})$", details, re.M)
    apple = code(path, *verify, "-R=anchor apple generic").returncode == 0
    distribution = code(path, *verify, "-R=" + DEVELOPER_ID).returncode == 0
    kind = "unclassified"
    if distribution:
        kind = "developer_id_application"
    elif apple and re.search(r"^Authority=Apple Development:", details, re.M):
        kind = "apple_development_label"
    elif "Signature=adhoc" in details:
        kind = "adhoc"
    elif not apple:
        kind = "apple_anchor_not_verified"
    facts = dict(signature="verified", signer=kind, team_present=bool(team),
                 expected_id=code(path, *verify, f'-R=identifier "{expected_id}"').returncode == 0,
                 runtime_label="runtime" in next((s for s in details.splitlines()
                                                 if s.startswith("CodeDirectory ")), ""))
    raw = code(path, "-d", "--xml", "--entitlements", "-")
    items = None
    if not raw.returncode:
        items = plistlib.loads(raw.stdout) if raw.stdout else {}
    for name, key in [("es_claim", "com.apple.developer.endpoint-security.client"),
                      ("library_exception", "com.apple.security.cs.disable-library-validation"),
                      ("debug_claim", "com.apple.security.get-task-allow")]:
        facts[name] = items.get(key) is True if isinstance(items, dict) else None
    return facts, team[1] if team else None


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("app", type=Path, help="Existing local IPv6 DDNS.app")
    parser.add_argument("--official", type=Path, help="Optional existing independent TailRemote.app")
    args = parser.parse_args()
    if sys.platform != "darwin" or os.getuid() == 0 or os.getuid() != os.geteuid():
        parser.error("Run as a regular logged-in macOS user only.")
    root = args.app.resolve(strict=True)
    host = root / "Contents/Helpers/TailRemote.app"
    if not root.is_dir() or host.resolve(strict=True) != host:
        raise ValueError()
    outer, outer_team = inspect(root, "com.ipv6ddns.app")
    nested, host_team = inspect(host, "com.reddawn.tailremote")
    result = dict(container=outer, embedded=nested,
                  same_known_team=bool(host_team and host_team == outer_team))
    if args.official:
        official = args.official.resolve(strict=True)
        if official == host or not official.is_dir():
            raise ValueError()
        reference, reference_team = inspect(official, "com.reddawn.tailremote")
        result.update(official=reference,
                      same_known_team_as_official=bool(host_team and host_team == reference_team))
    # Never emit names, paths, team IDs, certificate data, entitlements or tool output.
    print(json.dumps(result, sort_keys=True))


if __name__ == "__main__":
    try:
        main()
    except (OSError, ValueError, RuntimeError, subprocess.TimeoutExpired, plistlib.InvalidFileException):
        sys.exit("Inconclusive. Check local bundles and macOS tool availability.")
