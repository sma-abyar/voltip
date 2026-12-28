#!/usr/bin/env python3
"""Tests for fork/release_tool.py: sync keeps the fork version, apply stamps
only the three package.json versions in a build checkout.

Run: python3 -m unittest fork/test_release_tool.py  (from the repo root)
"""

import json
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

TOOL = Path(__file__).with_name("release_tool.py")


def run_tool(*args, cwd=None, env=None):
    return subprocess.run(
        [sys.executable, str(TOOL), *args],
        cwd=cwd,
        env=env,
        check=True,
        capture_output=True,
        text=True,
    )


def git(args, cwd):
    return subprocess.run(
        ["git", *args], cwd=cwd, check=True, capture_output=True, text=True
    ).stdout.strip()


class ForkReleaseTool(unittest.TestCase):
    def make_upstream(self, root: Path) -> str:
        repo = root / "upstream"
        repo.mkdir()
        git(["init", "-q", "-b", "main"], repo)
        git(["config", "user.email", "t@example.test"], repo)
        git(["config", "user.name", "t"], repo)
        (repo / "f.txt").write_text("one\n", encoding="utf-8")
        git(["add", "."], repo)
        git(["commit", "-qm", "one"], repo)
        git(["tag", "v0.3.3"], repo)
        for i in (2, 3):
            (repo / "f.txt").write_text(f"{i}\n", encoding="utf-8")
            git(["add", "."], repo)
            git(["commit", "-qm", f"c{i}"], repo)
        return git(["rev-parse", "HEAD"], repo)

    def make_tree(self, root: Path) -> Path:
        tree = root / "tree"
        (tree / "fork").mkdir(parents=True)
        (tree / "apps" / "desktop").mkdir(parents=True)
        (tree / "apps" / "mobile").mkdir(parents=True)
        (tree / "apps" / "desktop" / "src-tauri").mkdir(parents=True)
        manifest = {
            "version": "1.0.0",
            "upstream": {
                "repository": "sunerpy/voltip",
                "baseTag": "v0.1.0",
                "commitsSinceTag": 1,
                "commit": "0" * 40,
            },
        }
        (tree / "fork" / "release.json").write_text(json.dumps(manifest), encoding="utf-8")
        for rel in ("package.json", "apps/desktop/package.json", "apps/mobile/package.json"):
            (tree / rel).write_text(json.dumps({"name": "x", "version": "0.3.3"}), encoding="utf-8")
        conf = tree / "apps/desktop/src-tauri/tauri.conf.json"
        conf.write_text('{"version": "../../../package.json"}\n', encoding="utf-8")
        git(["init", "-q", "-b", "main"], tree)
        git(["config", "user.email", "t@example.test"], tree)
        git(["config", "user.name", "t"], tree)
        git(["add", "."], tree)
        git(["commit", "-qm", "tree"], tree)
        return tree

    def test_sync_updates_only_the_upstream_block(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            sha = self.make_upstream(root)
            tree = self.make_tree(root)
            manifest = tree / "fork" / "release.json"
            run_tool(
                "sync",
                sha,
                "--upstream",
                str(root / "upstream"),
                "--manifest",
                str(manifest),
            )
            data = json.loads(manifest.read_text(encoding="utf-8"))
            self.assertEqual(data["version"], "1.0.0", "sync must not bump the fork version")
            self.assertEqual(data["upstream"]["baseTag"], "v0.3.3")
            self.assertEqual(data["upstream"]["commitsSinceTag"], 2)
            self.assertEqual(data["upstream"]["commit"], sha)

    def test_apply_stamps_versions_and_leaves_tauri_ref_alone(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            sha = self.make_upstream(root)
            tree = self.make_tree(root)
            run_tool(
                "sync",
                sha,
                "--upstream",
                str(root / "upstream"),
                "--manifest",
                str(tree / "fork" / "release.json"),
            )
            conf_before = (tree / "apps/desktop/src-tauri/tauri.conf.json").read_text(encoding="utf-8")
            env_file = root / "github-env"
            import os

            env = {**os.environ, "GITHUB_ENV": str(env_file)}
            out = run_tool("apply", str(tree), env=env).stdout
            for rel in ("package.json", "apps/desktop/package.json", "apps/mobile/package.json"):
                pkg = json.loads((tree / rel).read_text(encoding="utf-8"))
                self.assertEqual(pkg["version"], "1.0.0", rel)
                self.assertEqual(pkg["name"], "x", rel)
            self.assertEqual(
                (tree / "apps/desktop/src-tauri/tauri.conf.json").read_text(encoding="utf-8"),
                conf_before,
                "the Tauri version reference to the root package stays as upstream wrote it",
            )
            data = json.loads((tree / "fork" / "release.json").read_text(encoding="utf-8"))
            self.assertEqual(data["version"], "1.0.0")
            self.assertEqual(data["upstream"]["commit"], sha, "apply must not touch upstream info")
            emitted = env_file.read_text(encoding="utf-8")
            self.assertIn("VITE_VOLTIP_FORK_BASE_TAG=v0.3.3", emitted)
            self.assertIn("VITE_VOLTIP_FORK_UPSTREAM_COUNT=2", emitted)
            self.assertIn(f"VITE_VOLTIP_FORK_UPSTREAM_SHA8={sha[:8]}", emitted)
            self.assertIn("VITE_VOLTIP_FORK_BUILD_SHA8=", emitted)
            self.assertIn("VITE_VOLTIP_FORK_BASE_TAG=v0.3.3", out)


if __name__ == "__main__":
    unittest.main()
