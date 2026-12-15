"""Offline test only. Read a local TailRemote object store, never fetch or listen."""
from pathlib import Path
import os
import runpy
import subprocess
import sys
import tempfile
import unittest

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[1]
WORK = HERE / ".work"


def compile_fixture(repo, work):
    upstream = runpy.run_path(str(ROOT / "scripts/check-tailremote.py"))
    lock = upstream["LOCK"]
    git = upstream["git"]
    # Never execute untracked files or depend on the user's working tree.
    checkout = work / "pinned"
    subprocess.run(["git", "clone", "-q", "--no-checkout", "--no-hardlinks",
                    "--local", str(repo.resolve()), str(checkout)], check=True)
    git(checkout, "checkout", "--detach", "--quiet", lock["commit"])
    if upstream["apply"](checkout) != lock["tree"]:
        raise ValueError("unexpected patched tree")
    src = checkout / "macos/Sources/TailRemote"
    direct = (src / "DirectNetwork.swift").read_text()
    server = (src / "Server.swift").read_text()

    def between(source, start, end):
        i = source.index(start)
        return source[i:source.index(end, i + len(start))]

    # Only dependencies on the HTTP adapter, JSON decoder and mutable config
    # are stubbed. Extract the auth, rate limit, cookie and origin checks verbatim.
    code = "import Foundation\nstruct DirectNetworkConfig {\n"
    code += "    var enabled = true\n    let token: String\n"
    code += between(direct, "    static func constantTimeEqual(", "\n}") + "\n}\n"
    code += """final class PinnedAuth {
    let directConfig: DirectNetworkConfig
    var authFailures: [String:[Date]] = [:]
    init(token: String) { directConfig = DirectNetworkConfig(token: token) }
"""
    code += between(server, "    private static let directCookieName", "    private static let authMaxFailures").replace("private ", "")
    code += next(line for line in server.splitlines() if "static let authMaxFailures" in line) + "\n"
    code += between(server, "    private func isRateLimited", "    private func handleDirectAuth")
    code += between(server, "    private func completeDirectAuth", "    // MARK: - Shared File").replace("private func ", "func ")
    media = (src / "Media/MediaEngine.swift").read_text()
    code += "}\nextension PinnedMedia {\n"
    for marker in ("pictureReady", "requestKeyframe"):
        code += next(line for line in media.splitlines() if "static let " + marker + " =" in line) + "\n"
    code += "    func wire() {\n"
    code += between(media, "        transport.onConnected = ", "    func notifyDirectionChange()")
    daemon = (src / "Platform/PrivilegedInputDaemon.swift").read_text()
    policy = between(daemon, "    static func setEnabled(", "\n}")
    policy = policy.replace("SMAppService.", "MockService.")
    if "import " in policy or "SMAppService" in policy:
        raise ValueError("expected isolated service policy")
    code += "}\nenum Registration {\n    static let service = MockService.shared\n"
    (work / "Upstream.swift").write_text(code + policy + "\n}\n")
    subprocess.run(["swiftc", "-module-cache-path", str(WORK / "modules"),
                    str(HERE / "MediaFixture.swift"), str(HERE / "PeerTrust.swift"),
                    str(HERE / "Approval.swift"), str(HERE / "Window.swift"), str(HERE / "Fixture.swift"),
                    str(work / "Upstream.swift"), "-o", str(work / "fixture")], check=True)
    return checkout / "gateway"


if __name__ == "__main__":
    if len(sys.argv) != 2:
        sys.exit("Usage: python3 -B run.py /path/to/local/tailremote")
    WORK.mkdir(exist_ok=True, mode=0o700)
    with tempfile.TemporaryDirectory(dir=WORK) as tmp:
        work = Path(tmp)
        tempfile.tempdir = tmp
        os.environ["TMPDIR"] = tmp
        gateway = compile_fixture(Path(sys.argv[1]), work)
        sys.path.insert(0, str(gateway))
        import checks
        checks.work = work
        checks.prepare()
        result = unittest.TextTestRunner(verbosity=2).run(unittest.defaultTestLoader.loadTestsFromModule(checks))
        sys.exit(not result.wasSuccessful())
