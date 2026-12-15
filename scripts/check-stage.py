"""Check the actual stage. Never start the host, DDNS service or gateway."""
import platform as system
import plistlib
import subprocess
import sys
from pathlib import Path


def require(ok, path):
    if not ok:
        raise ValueError(str(path))


def check(platform, root):
    root = root.resolve(strict=True)
    for p in root.rglob("*"):
        require(p.resolve(strict=True).is_relative_to(root), p)
    if platform == "mac":
        helpers = root / "Contents/Helpers"
        host = helpers / "TailRemote.app"
        gateway = helpers / "DDNSGateway.app"
        require(set(helpers.iterdir()) == {host, gateway}, helpers)
        for app, exe, bid in [(root, "IPv6-DDNS", "com.ipv6ddns.app"),
                              (host, "TailRemote", "com.reddawn.tailremote"),
                              (gateway, "DDNSGateway", "com.ipv6ddns.gateway")]:
            c = app / "Contents"
            info = plistlib.loads((c / "Info.plist").read_bytes())
            require((info["CFBundleIdentifier"], info["CFBundleExecutable"]) == (bid, exe), app)
            # No privileged service in this generation, including the outer app.
            require(not (c / "Library").exists() and "SMPrivilegedExecutables" not in info, c)
            if app != root:
                require(info["LSUIElement"], c)
            subprocess.run(["lipo", str(c / "MacOS" / exe), "-verify_arch", system.machine()], check=True)
        # Catch accidental standalone builds even if packaging stripped the plist.
        binary = (host / "Contents/MacOS/TailRemote").read_bytes()
        for marker in (b"/var/run/tailremote/input.sock", b"com.reddawn.tailremote.daemon.plist"):
            require(marker not in binary, host)
        web = host / "Contents/Resources/Web"
        require(any((gateway / "Contents/Frameworks").rglob("*.so")), gateway)
    elif platform == "win":
        helpers = root / "Helpers"
        web = helpers / "Web"
        for exe in (root / "IPv6-DDNS.exe", helpers / "TailRemote.exe",
                    helpers / "DDNSGateway/DDNSGateway.exe"):
            with exe.open("rb") as f:
                require(f.read(2) == b"MZ", exe)
                f.seek(60)
                f.seek(int.from_bytes(f.read(4), "little"))
                require(f.read(6) == b"PE\0\0d\x86", exe)
        require(any((helpers / "DDNSGateway").rglob("*.pyd")), helpers)
    else:
        raise ValueError(platform)
    for name in ("index.html", "app.js"):
        require((web / name).stat().st_size > 0, name)
    print(platform, "stage verified")


if __name__ == "__main__":
    check(sys.argv[1], Path(sys.argv[2]))
