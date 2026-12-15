import runpy
from pathlib import Path
import tempfile
import unittest

def load(script):
    return runpy.run_path(str(Path(__file__).with_name(script)))

class Tools(unittest.TestCase):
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
