import plistlib
import runpy
from pathlib import Path
import tempfile
import unittest
from unittest.mock import patch

def load(script):
    return runpy.run_path(str(Path(__file__).with_name(script)))

class Tools(unittest.TestCase):
    def test_mac_launch_domains(self):
        # Parse production plist templates with synthetic substitutions only.
        # This never queries the local machine or invokes launchctl.
        source = (Path(__file__).resolve().parents[1] / "src/mac/platform.rs").read_text()
        def plist(name, **values):
            body = source.split("pub fn " + name + "(", 1)[1]
            xml = body.split('r#"', 1)[1].split('"#', 1)[0]
            return plistlib.loads(xml.format(**values).encode())
        tray = plist("tray_plist", TRAY_LABEL="test.tray", tray="/fixture/gui")
        self.assertEqual(tray["LimitLoadToSessionType"], "Aqua")
        self.assertEqual(tray["ProgramArguments"], ["/fixture/gui", "--tray"])
        self.assertNotIn("Sockets", tray)
        for start in ("true", "false"):
            daemon = plist("daemon_plist", LABEL="test.ddns", EXECUTABLE="/fixture/service",
                           run_at_load=start, keep_alive="", uid=501, gid=20, SOCKET="/fixture/socket")
            self.assertEqual(daemon["ProgramArguments"], ["/fixture/service", "--service"])
            self.assertEqual(daemon["RunAtLoad"], start == "true")
            self.assertEqual(set(daemon["Sockets"]), {"Listener"})
            listener = daemon["Sockets"]["Listener"]
            self.assertEqual((listener["SockFamily"], listener["SockPathMode"]), ("Unix", 0o600))
            self.assertNotIn("LoginWindow", str(daemon))

    def test_mac_rejects_privileged_staging(self):
        check = load("check-stage.py")["check"]
        with tempfile.TemporaryDirectory() as tmp, patch("subprocess.run") as lipo:
            root = Path(tmp)
            helpers = root / "Contents/Helpers"
            host = helpers / "TailRemote.app"
            gateway = helpers / "DDNSGateway.app"
            for app, exe, bid in [(root, "IPv6-DDNS", "com.ipv6ddns.app"),
                                  (host, "TailRemote", "com.reddawn.tailremote"),
                                  (gateway, "DDNSGateway", "com.ipv6ddns.gateway")]:
                c = app / "Contents"
                (c / "MacOS").mkdir(parents=True)
                (c / "MacOS" / exe).write_bytes(b"--ddns-session")
                (c / "Info.plist").write_bytes(plistlib.dumps(dict(
                    CFBundleIdentifier=bid, CFBundleExecutable=exe, LSUIElement=True)))
            web = host / "Contents/Resources/Web"
            web.mkdir(parents=True)
            for name in ("index.html", "app.js"):
                (web / name).write_text("fixture")
            (gateway / "Contents/Frameworks").mkdir()
            (gateway / "Contents/Frameworks/test.so").touch()
            check("mac", root)
            self.assertTrue(all(call.args[0][0] == "lipo" for call in lipo.call_args_list))
            for app in (root, host, gateway):
                library = app / "Contents/Library"
                library.mkdir()
                with self.assertRaises(ValueError):
                    check("mac", root)
                library.rmdir()
            exe = host / "Contents/MacOS/TailRemote"
            for content in [b"--ddns-session /var/run/tailremote/input.sock",
                            b"--ddns-session com.reddawn.tailremote.daemon.plist"]:
                exe.write_bytes(content)
                with self.assertRaises(ValueError):
                    check("mac", root)
            exe.write_bytes(b"--ddns-session")
            plist = root / "Contents/Info.plist"
            info = plistlib.loads(plist.read_bytes())
            info["SMPrivilegedExecutables"] = {}
            plist.write_bytes(plistlib.dumps(info))
            with self.assertRaises(ValueError):
                check("mac", root)

    def test_codesign_entitlements_require_xml(self):
        read = load("local-sign-macos.py")["read_entitlements"]
        target = Path("Fixture.app")
        expected = {"fixture": True}
        with patch("subprocess.check_output", return_value=plistlib.dumps(expected)) as output:
            self.assertEqual(read(target), expected)
            output.assert_called_once_with(["codesign", "-d", "--xml", "--entitlements", "-", target])
            output.return_value = b"[Dict]"
            with self.assertRaises(plistlib.InvalidFileException):
                read(target)
            output.return_value = b""
            self.assertEqual(read(target), {})

    def test_addresses(self):
        render = load("safari-bookmarks.py")["render"]
        html = render([("书房 <A>", "Mac.example.test"), ("重复", "mac.example.test")])
        self.assertEqual(html.count("https://mac.example.test:8443/"), 1)
        self.assertIn("书房 &lt;A&gt;", html)
        for v in ("a.test/?x", "x@a.test", "a.test#fragment", "a.test:8443", "127.0.0.1"):
            with self.assertRaises(ValueError):
                render([("fixture", v)])

    def test_windows_stage(self):
        check = load("check-stage.py")["check"]
        with tempfile.TemporaryDirectory() as temp:
            root = Path(temp)
            for name in ("IPv6-DDNS.exe", "Helpers/TailRemote.exe", "Helpers/DDNSGateway/DDNSGateway.exe"):
                p = root / name
                p.parent.mkdir(parents=True, exist_ok=True)
                p.write_bytes(b"MZ" + bytes(58) + (64).to_bytes(4, "little") + b"PE\0\0d\x86")
            (root / "Helpers/DDNSGateway/runtime.pyd").touch()
            web = root / "Helpers/Web"
            web.mkdir()
            (web / "index.html").write_text("test")
            with self.assertRaises(FileNotFoundError):
                check("win", root)
            (web / "app.js").write_text("test")
            check("win", root)
            (root / "Helpers/TailRemote.exe").write_bytes(b"invalid")
            with self.assertRaises(ValueError):
                check("win", root)

    def test_gateway_compat_is_explicit_and_local(self):
        module = load("local-sign-macos.py")
        policy = module["local_entitlements"]
        for bid in (None, "com.ipv6ddns.app", "com.reddawn.tailremote", module["GATEWAY"]):
            self.assertEqual(policy(bid, False), {})
            self.assertEqual(policy(bid, True), {module["LOCAL_LIBRARY_EXCEPTION"]: True}
                             if bid == module["GATEWAY"] else {})
        for script in ("sign-macos.sh", "sign-helpers.py"):
            self.assertNotIn(module["LOCAL_LIBRARY_EXCEPTION"],
                             Path(__file__).with_name(script).read_text())
        with patch("subprocess.run") as run:
            run.return_value.returncode = 0
            run.return_value.stdout = b""
            with self.assertRaises(SystemExit):
                module["smoke"]("/fixture")
            run.return_value.stdout = b"DDNSGateway self-test OK\n"
            module["smoke"]("/fixture")
            self.assertEqual(run.call_args.args[0], ["/fixture", "--self-test"])
            run.return_value.returncode = 1
            with self.assertRaises(SystemExit):
                module["smoke"]("/fixture")

    def test_test_signing_order(self):
        with tempfile.TemporaryDirectory() as temp:
            root = Path(temp)
            f = root / "Contents/Helpers/DDNSGateway.app/Contents/Frameworks/Python.framework"
            f.mkdir(parents=True)
            targets = list(load("local-sign-macos.py")["plan"](root))
            self.assertEqual([bid for _, bid in targets], [
                None, "com.reddawn.tailremote", "com.ipv6ddns.gateway", "com.ipv6ddns.app"])
            self.assertEqual(targets[-1][0], root)

if __name__ == "__main__":
    unittest.main()
