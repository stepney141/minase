#!/usr/bin/env python3
"""Release verification and draft publishing helpers invoked by GitHub Actions.

Subcommands:
  resolve-tag <tag> [--expected-crate {minase,minase-core}] [--repo-root DIR] [--github-output FILE]
      Verify that <tag> matches the target crate's Cargo.toml version and emit
      crate metadata as key=value pairs.
  verify-package {minase,minase-core} [--repo-root DIR] [--allow-dirty]
      Verify package contents (and allowed nets/ files for minase) with `cargo package`.
  publish-draft <tag> --expected-crate {minase,minase-core} --repo OWNER/NAME
      [--artifacts-dir DIR] [--repo-root DIR]
      Extract release notes, generate checksums for engine releases, and create or
      update the draft GitHub Release via `gh`.
"""

from __future__ import annotations

import argparse
import pathlib
import subprocess
import sys
import tempfile
import tomllib
from collections.abc import Callable, Iterable, Sequence

import dist

CRATES: tuple[str, str] = ("minase", "minase-core")

EXPECTED_MINASE_NETS: frozenset[str] = frozenset(
    {
        "nets/nnue-epoch0-pst.bin",
        "nets/pst-init.bin",
        "nets/pst.bin",
        "nets/test-layer-stack.bin",
    }
)


def resolve_tag_metadata(
    tag: str,
    repo_root: pathlib.Path,
    *,
    expected_crate: str | None = None,
) -> dict[str, str]:
    """Parse a crate release tag and verify it against Cargo.toml."""
    if not tag or any(ch.isspace() for ch in tag):
        raise ValueError(f"invalid tag name: {tag!r}")

    if tag.startswith("minase-core-v"):
        crate = "minase-core"
        version = tag.removeprefix("minase-core-v")
        manifest = repo_root / "crates/minase-core/Cargo.toml"
        changelog = "crates/minase-core/CHANGELOG.md"
    elif tag.startswith("v"):
        crate = "minase"
        version = tag.removeprefix("v")
        manifest = repo_root / "crates/minase/Cargo.toml"
        changelog = "CHANGELOG.md"
    else:
        raise ValueError(f"unsupported release tag: {tag!r}")

    if expected_crate is not None and crate != expected_crate:
        raise ValueError(
            f"tag {tag!r} resolves to crate {crate!r}, expected {expected_crate!r}"
        )

    if not version:
        raise ValueError(f"tag {tag!r} has an empty version")

    data = tomllib.loads(manifest.read_text(encoding="utf-8"))
    manifest_version = data["package"]["version"]
    if manifest_version != version:
        raise ValueError(
            f"tag {tag} expects {crate} version {version}, "
            f"but {manifest} has {manifest_version}"
        )

    return {
        "crate": crate,
        "version": version,
        "changelog": changelog,
        "prerelease": "true" if "-" in version else "false",
        "title": f"{crate} v{version}",
    }


def check_nets_list(package_files: Iterable[str]) -> None:
    """Verify that the packaged nets/ files exactly match the allowlist."""
    actual_nets = frozenset(
        line.strip()
        for line in package_files
        if line.strip().startswith("nets/")
    )
    if actual_nets != EXPECTED_MINASE_NETS:
        raise ValueError(
            "unexpected files under nets/ in minase package:\n"
            f"  expected: {sorted(EXPECTED_MINASE_NETS)}\n"
            f"  actual:   {sorted(actual_nets)}"
        )


def extract_release_notes(changelog_text: str, tag: str) -> str:
    """Return the markdown body for `tag` without the top-level heading."""
    if not tag or any(ch.isspace() for ch in tag):
        raise ValueError(f"invalid tag name: {tag!r}")

    prefix = f"## {tag} ("
    lines = changelog_text.splitlines()
    matches: list[int] = [
        idx
        for idx, line in enumerate(lines)
        if line.startswith(prefix) and line.endswith(")")
    ]

    if not matches:
        raise ValueError(f"release section for tag {tag!r} not found")
    if len(matches) > 1:
        raise ValueError(f"multiple release sections found for tag {tag!r}")

    start = matches[0] + 1
    end = len(lines)
    for idx in range(start, len(lines)):
        if lines[idx].startswith("## "):
            end = idx
            break

    body = "\n".join(lines[start:end]).strip()
    if not body:
        raise ValueError(f"release section for tag {tag!r} is empty")
    return body + "\n"


def run_process(
    cmd: Sequence[str],
    *,
    cwd: pathlib.Path | None = None,
    capture_output: bool = False,
) -> str:
    """Run an external command and raise RuntimeError on non-zero exit."""
    proc = subprocess.run(
        list(cmd),
        cwd=cwd,
        capture_output=capture_output,
        text=True,
        check=False,
    )
    if proc.returncode != 0:
        detail = proc.stderr.strip() if capture_output and proc.stderr else ""
        suffix = f":\n{detail}" if detail else ""
        raise RuntimeError(f"{' '.join(cmd)} failed (exit {proc.returncode}){suffix}")
    return proc.stdout if capture_output else ""


def verify_package(
    crate: str,
    repo_root: pathlib.Path,
    *,
    allow_dirty: bool = False,
    runner: Callable[..., str] = run_process,
) -> None:
    """Verify crate packaging, including the nets/ allowlist for minase."""
    dirty = ["--allow-dirty"] if allow_dirty else []
    if crate == "minase-core":
        runner(["cargo", "package", "-p", "minase-core", "--locked", *dirty], cwd=repo_root)
        return
    if crate == "minase":
        listing = runner(
            ["cargo", "package", "-p", "minase", "--list", *dirty],
            cwd=repo_root,
            capture_output=True,
        )
        check_nets_list(listing.splitlines())
        # `cargo package` resolves minase-core from crates.io even with --no-verify, so the
        # minase-core version that minase requires must be published before the engine tag
        # is pushed (docs/guides/release.md, step 4). `cargo publish` itself stays manual.
        runner(
            ["cargo", "package", "-p", "minase", "--locked", "--no-verify", *dirty],
            cwd=repo_root,
        )
        return
    raise ValueError(f"unsupported crate: {crate!r}")


def parse_release_state(tsv_output: str, tag: str) -> str:
    """Classify the GitHub Release state for `tag` as absent, draft, or published."""
    matches: list[str] = []
    for line in tsv_output.splitlines():
        if not line.strip():
            continue
        fields = line.split("\t")
        if len(fields) != 2 or fields[1] not in ("true", "false"):
            raise ValueError(f"unexpected release listing entry: {line!r}")
        if fields[0] == tag:
            matches.append(fields[1])
    if not matches:
        return "absent"
    if len(matches) > 1:
        raise ValueError(f"multiple releases found for {tag!r}")
    return "draft" if matches[0] == "true" else "published"


def publish_draft(
    tag: str,
    expected_crate: str,
    repo: str,
    repo_root: pathlib.Path,
    *,
    artifacts_dir: pathlib.Path | None = None,
    runner: Callable[..., str] = run_process,
    checksum_fn: Callable[[pathlib.Path, str], None] = dist.checksums,
) -> str:
    """Create or update a draft GitHub Release for a validated crate tag."""
    if not repo or any(ch.isspace() for ch in repo) or repo.count("/") != 1:
        raise ValueError(f"invalid repository name: {repo!r}")
    if expected_crate == "minase" and artifacts_dir is None:
        raise ValueError("--artifacts-dir is required for minase releases")
    if expected_crate == "minase-core" and artifacts_dir is not None:
        raise ValueError("--artifacts-dir is not allowed for minase-core releases")

    meta = resolve_tag_metadata(tag, repo_root, expected_crate=expected_crate)
    notes = extract_release_notes(
        (repo_root / meta["changelog"]).read_text(encoding="utf-8"),
        tag,
    )

    upload_files: list[pathlib.Path] = []
    if artifacts_dir is not None:
        checksum_fn(artifacts_dir, meta["version"])
        notes += (
            f"\nThe corresponding source for these binaries is available at "
            f"https://github.com/{repo}/tree/{tag}. "
            f"Verify the downloads with `SHA256SUMS.txt`.\n"
        )
        upload_files = sorted(artifacts_dir.iterdir())

    # The paginated listing includes drafts with the publish job's write token.
    listing = runner(
        [
            "gh", "api", "--paginate",
            f"repos/{repo}/releases?per_page=100",
            "--jq", ".[] | [.tag_name, .draft] | @tsv",
        ],
        capture_output=True,
    )
    state = parse_release_state(listing, tag)

    if expected_crate == "minase-core":
        if state != "absent":
            return f"Release for {tag} already exists; skipping draft creation."
    elif state == "published":
        raise ValueError(f"Release for {tag} is already published; refusing to change it.")

    if state == "absent":
        with tempfile.TemporaryDirectory() as tmp:
            notes_file = pathlib.Path(tmp) / "release-notes.md"
            notes_file.write_text(notes, encoding="utf-8", newline="\n")
            create_cmd = [
                "gh", "release", "create", tag,
                "--draft",
                "--verify-tag",
                "--title", meta["title"],
                "--notes-file", str(notes_file),
            ]
            if meta["prerelease"] == "true":
                create_cmd.append("--prerelease")
            runner(create_cmd)

    if upload_files:
        runner(["gh", "release", "upload", tag, *(str(path) for path in upload_files), "--clobber"])
        return f"Uploaded {len(upload_files)} release assets to draft {tag}."

    return f"Created draft release for {tag}."


def _cmd_resolve_tag(args: argparse.Namespace) -> int:
    metadata = resolve_tag_metadata(
        args.tag,
        pathlib.Path(args.repo_root),
        expected_crate=args.expected_crate,
    )
    rendered = "".join(f"{key}={value}\n" for key, value in metadata.items())
    if args.github_output is not None:
        with pathlib.Path(args.github_output).open("a", encoding="utf-8", newline="\n") as out:
            out.write(rendered)
    else:
        sys.stdout.write(rendered)
    return 0


def _cmd_verify_package(args: argparse.Namespace) -> int:
    verify_package(args.crate, pathlib.Path(args.repo_root), allow_dirty=args.allow_dirty)
    return 0


def _cmd_publish_draft(args: argparse.Namespace) -> int:
    message = publish_draft(
        args.tag,
        args.expected_crate,
        args.repo,
        pathlib.Path(args.repo_root),
        artifacts_dir=args.artifacts_dir,
    )
    print(message)
    return 0


def build_parser() -> argparse.ArgumentParser:
    parser = argparse.ArgumentParser(
        description="Release verification and draft publishing helpers for minase."
    )
    subparsers = parser.add_subparsers(dest="command", required=True)

    resolve_p = subparsers.add_parser(
        "resolve-tag",
        help="Validate a release tag against Cargo.toml and print metadata.",
    )
    resolve_p.add_argument("tag", help="Git tag name (vX.Y.Z or minase-core-vX.Y.Z)")
    resolve_p.add_argument(
        "--expected-crate",
        choices=CRATES,
        default=None,
        help="Fail if the tag does not belong to this crate",
    )
    resolve_p.add_argument(
        "--repo-root",
        default=".",
        help="Path to the repository root (default: current directory)",
    )
    resolve_p.add_argument(
        "--github-output",
        default=None,
        help="Append key=value outputs to this file instead of stdout",
    )
    resolve_p.set_defaults(func=_cmd_resolve_tag)

    pkg_p = subparsers.add_parser(
        "verify-package",
        help="Verify crate packaging and nets/ allowlist.",
    )
    pkg_p.add_argument("crate", choices=CRATES, help="Crate to package-verify")
    pkg_p.add_argument(
        "--repo-root",
        default=".",
        help="Path to the repository root (default: current directory)",
    )
    pkg_p.add_argument(
        "--allow-dirty",
        action="store_true",
        help="Pass --allow-dirty to cargo package",
    )
    pkg_p.set_defaults(func=_cmd_verify_package)

    pub_p = subparsers.add_parser(
        "publish-draft",
        help="Create or update a draft GitHub Release for a validated crate tag.",
    )
    pub_p.add_argument("tag", help="Git tag name (vX.Y.Z or minase-core-vX.Y.Z)")
    pub_p.add_argument(
        "--expected-crate",
        choices=CRATES,
        required=True,
        help="Crate being released",
    )
    pub_p.add_argument(
        "--repo",
        required=True,
        help="GitHub repository in OWNER/NAME form",
    )
    pub_p.add_argument(
        "--artifacts-dir",
        type=pathlib.Path,
        default=None,
        help="Directory holding the 9 engine archives (required for minase)",
    )
    pub_p.add_argument(
        "--repo-root",
        default=".",
        help="Path to the repository root (default: current directory)",
    )
    pub_p.set_defaults(func=_cmd_publish_draft)

    return parser


def main(argv: list[str]) -> int:
    parser = build_parser()
    args = parser.parse_args(argv)
    try:
        return args.func(args)
    except (OSError, ValueError, RuntimeError, KeyError, tomllib.TOMLDecodeError) as exc:
        print(f"error: {exc}", file=sys.stderr)
        return 1


if __name__ == "__main__":
    raise SystemExit(main(sys.argv[1:]))
