#!/usr/bin/env python3
"""Fork release versioning (see fork/release.json).

Two subcommands, used by the bash wrappers in this folder and by CI:

  sync <upstream-sha> [--upstream URL] [--manifest PATH]
      Recompute the manifest's `upstream` block from the upstream repository:
      canonical vX.Y.Z tag, distance from that tag, and the full commit.
      Only the upstream block changes; the fork `version` is never touched.

  apply <dir>
      In a build checkout (temporary, never committed back): set the version
      of the root and desktop/mobile package.json files to the manifest
      version, and print the VITE_VOLTIP_FORK_* lines the About pane reads.
      Lines also go to $GITHUB_ENV when the variable is set.
"""

import argparse
import json
import os
import re
import subprocess
import sys
import tempfile
from pathlib import Path

TAG_RE = re.compile(r"^(v\d+\.\d+\.\d+)-(\d+)-g[0-9a-f]{8}$")
SEMVER_RE = re.compile(r"^v\d+\.\d+\.\d+$")
DEFAULT_UPSTREAM = "https://github.com/sunerpy/voltip.git"
PACKAGES = ("package.json", "apps/desktop/package.json", "apps/mobile/package.json")


def load_manifest(path: Path) -> dict:
    return json.loads(path.read_text(encoding="utf-8"))


def save_manifest(path: Path, data: dict) -> None:
    path.write_text(json.dumps(data, indent=2) + "\n", encoding="utf-8")


def git(args, cwd) -> str:
    return subprocess.run(
        ["git", *args], cwd=cwd, check=True, capture_output=True, text=True
    ).stdout.strip()


def repo_name(url: str) -> str:
    cleaned = url.rstrip("/")
    if cleaned.endswith(".git"):
        cleaned = cleaned[: -len(".git")]
    parts = cleaned.split("://", 1)[-1].split("/")
    return "/".join(parts[-2:]) if len(parts) >= 2 else cleaned


def cmd_sync(args) -> int:
    manifest = Path(args.manifest)
    data = load_manifest(manifest)
    with tempfile.TemporaryDirectory(prefix="voltip-upstream-") as tmp:
        git(["init", "-q"], tmp)
        git(["remote", "add", "upstream", args.upstream], tmp)
        git(["fetch", "-q", "--tags", "upstream"], tmp)
        sha = git(["rev-parse", f"{args.sha}^{{commit}}"], tmp)
        described = git(
            ["describe", "--tags", "--match", "v[0-9]*", "--long", "--abbrev=8", sha], tmp
        )
        match = TAG_RE.match(described)
        if match is None or SEMVER_RE.match(match.group(1)) is None:
            raise SystemExit(f"not a canonical upstream release line: {described}")
        tag, count = match.group(1), int(match.group(2))
        actual = int(git(["rev-list", "--count", f"{tag}..{sha}"], tmp))
        if actual != count:
            raise SystemExit(f"distance mismatch for {tag}: describe says {count}, rev-list {actual}")
    data["upstream"] = {
        "repository": repo_name(args.upstream),
        "baseTag": tag,
        "commitsSinceTag": count,
        "commit": sha,
    }
    save_manifest(manifest, data)
    print(f"upstream synced: {tag} +{count} {sha[:8]} (fork version stays {data['version']})")
    return 0


def build_sha(directory: Path) -> str | None:
    given = os.environ.get("VOLTIP_BUILD_SHA")
    if given:
        return given
    if (directory / ".git").exists():
        try:
            return git(["rev-parse", "HEAD"], directory)
        except subprocess.CalledProcessError:
            return None
    return None


def cmd_apply(args) -> int:
    root = Path(args.dir)
    manifest = load_manifest(root / "fork" / "release.json")
    version = manifest["version"]
    for rel in PACKAGES:
        path = root / rel
        pkg = json.loads(path.read_text(encoding="utf-8"))
        pkg["version"] = version
        path.write_text(json.dumps(pkg, indent=2) + "\n", encoding="utf-8")
    upstream = manifest.get("upstream", {})
    sha = str(upstream.get("commit", ""))
    lines = []
    if upstream.get("baseTag"):
        lines.append(f"VITE_VOLTIP_FORK_BASE_TAG={upstream['baseTag']}")
        lines.append(f"VITE_VOLTIP_FORK_UPSTREAM_COUNT={upstream.get('commitsSinceTag', 0)}")
    if sha:
        lines.append(f"VITE_VOLTIP_FORK_UPSTREAM_SHA8={sha[:8]}")
    built = build_sha(root)
    if built:
        lines.append(f"VITE_VOLTIP_FORK_BUILD_SHA8={built[:8]}")
    for line in lines:
        print(line)
    github_env = os.environ.get("GITHUB_ENV")
    if github_env and lines:
        with open(github_env, "a", encoding="utf-8") as fh:
            fh.write("\n".join(lines) + "\n")
    print(f"applied fork version {version} to {len(PACKAGES)} package.json files")
    return 0


def main(argv=None) -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    sub = parser.add_subparsers(dest="command", required=True)
    sync = sub.add_parser("sync", help="update the manifest upstream block from an upstream SHA")
    sync.add_argument("sha")
    sync.add_argument("--upstream", default=DEFAULT_UPSTREAM)
    sync.add_argument("--manifest", default="fork/release.json")
    sync.set_defaults(run=cmd_sync)
    apply_ = sub.add_parser("apply", help="stamp the fork version onto a build checkout")
    apply_.add_argument("dir", nargs="?", default=".")
    apply_.set_defaults(run=cmd_apply)
    args = parser.parse_args(argv)
    return args.run(args)


if __name__ == "__main__":
    sys.exit(main())
