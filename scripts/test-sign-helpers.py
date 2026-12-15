"""Check the command plan using a synthetic bundle. Does not use a keychain."""
from pathlib import Path
import plistlib
import runpy
import tempfile
import unittest

sign = runpy.run_path(str(Path(__file__).with_name("sign-helpers.py")))["sign"]


class Signing(unittest.TestCase):
    def test_order(self):
        with tempfile.TemporaryDirectory() as d:
            outer = Path(d).resolve()
            helpers = outer / "Contents/Helpers"
            ids = {"TailRemote.app": "com.reddawn.tailremote", "DDNSGateway.app": "com.ipv6ddns.gateway"}
            for name, bid in ids.items():
                c = helpers / name / "Contents"
                (c / "MacOS").mkdir(parents=True)
                exe = name[:-4]
                (c / "MacOS" / exe).touch()
                (c / "Info.plist").write_bytes(plistlib.dumps(dict(
                    CFBundleIdentifier=bid, CFBundleExecutable=exe, LSUIElement=True)))
            lib = c / "Frameworks/Python.framework/Versions/3.12/Python"
            lib.parent.mkdir(parents=True)
            lib.touch()
            signed = []

            def mock(cmd, **kw):
                if cmd[0] == "file":
                    return b"Mach-O" if cmd[-1] == str(lib) else b""
                target = Path(cmd[-1]).name
                if "--force" in cmd:
                    self.assertNotIn("--deep", cmd)
                    signed.append(target)
                if "-dr" in cmd:
                    return f"designated => {ids[target]} TESTTEAM00".encode()
                return b""

            sign(outer, "fixture", "temporary", "TESTTEAM00", mock)
            self.assertEqual(signed, ["TailRemote.app", "Python", "Python.framework", "DDNSGateway.app"])
            (c / "escape").symlink_to(outer)
            with self.assertRaises(ValueError):
                sign(outer, "fixture", "temporary", "TESTTEAM00", mock)


if __name__ == "__main__":
    unittest.main()
