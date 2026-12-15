"""Inspect upstream in a disposable bare repo. Never execute candidate code."""
import argparse
import json
import os
from pathlib import Path
import re
import subprocess
import tempfile

ROOT = Path(__file__).resolve().parents[1] / "upstream-patches"
LOCK = json.loads((ROOT / "lock.json").read_text())
URL = "https://github.com/LewisOrton/tailremote.git"
PIN = LOCK["commit"]


def git(repo, *args, index=None):
    env = dict(os.environ, GIT_TERMINAL_PROMPT="0")
    if index:
        env["GIT_INDEX_FILE"] = str(index)
    return subprocess.check_output(["git", "-C", str(repo), *args],
                                   env=env, text=True).strip()


def apply(repo, index=None):
    for name in LOCK["series"]:
        if not re.fullmatch(r"[0-9]{2}-[a-z0-9-]+\.patch", name):
            raise ValueError("Invalid patch name")
        print("  checking", name, flush=True)
        git(repo, "apply", "--cached" if index else "--index",
            str(ROOT / name), index=index)
    return git(repo, "write-tree", index=index)


def inspect(repo):
    repo.mkdir()
    git(repo, "init", "--bare", "--quiet")
    git(repo, "fetch", "--quiet", "--no-recurse-submodules", URL,
        LOCK["ref"] + ":refs/heads/main", "refs/tags/*:refs/tags/*")
    tags = [t for t in git(repo, "tag", "--list").splitlines()
            if re.fullmatch(r"v[0-9]+\.[0-9]+\.[0-9]+", t)]
    stable = max(tags, key=lambda t: tuple(map(int, t[1:].split("."))))
    print("Locked", PIN, "previous", LOCK["previous"])
    index = repo.parent / "scratch-index"
    failed = False
    for label, ref in [("locked", PIN), ("main", "refs/heads/main"),
                       (stable, "refs/tags/" + stable)]:
        sha = git(repo, "rev-parse", "--verify", ref + "^{commit}")
        ahead, behind = git(repo, "rev-list", "--left-right", "--count",
                            PIN + "..." + sha).split()
        print(f"{label} {sha} | pin behind {behind}, ahead {ahead}")
        print(f"{URL[:-4]}/compare/{PIN}...{sha}")
        git(repo, "read-tree", sha, index=index)
        try:
            tree = apply(repo, index)
        except subprocess.CalledProcessError:
            failed = True
            print("  CONFLICT: see git diagnostics above")
            continue
        if label == "locked" and tree != LOCK["tree"]:
            raise ValueError("Locked source tree mismatch")
        print("  applies cleanly, tree", tree)
    return int(failed)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--apply-locked", type=Path, help="Apply only to a fresh pinned checkout")
    repo = parser.parse_args().apply_locked
    if (LOCK["repository"] != URL or LOCK["ref"] != "refs/heads/main"
            or not re.fullmatch("[0-9a-f]{40}", PIN)):
        raise ValueError("Invalid upstream lock")
    if repo:
        if git(repo, "rev-parse", "HEAD") != PIN or git(repo, "status", "--porcelain"):
            raise ValueError("Expected a clean checkout of the exact pin")
        if apply(repo) != LOCK["tree"]:
            raise ValueError("Unexpected patched tree")
        return 0
    with tempfile.TemporaryDirectory() as tmp:
        return inspect(Path(tmp) / "repo.git")


if __name__ == "__main__":
    raise SystemExit(main())
