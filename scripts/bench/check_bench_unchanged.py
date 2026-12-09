#!/usr/bin/env python3
"""探索結果を変えないと申告した範囲、または指定した2コミットを照合する。"""

import argparse
from dataclasses import dataclass
from fnmatch import fnmatchcase
from functools import cache
import hashlib
import os
from pathlib import Path
import re
import subprocess
import sys
import tempfile
import tomllib

from bench_usi import run_alpha_bench, run_usi
from bench_validation import compare_outputs, validate_alpha, validate_mcts

POLICY_START = "ff7c619f14d6bfe24248eeebb9477e4224c24b8e"
UNCHANGED_TYPES = {"perf", "refactor", "test", "docs", "build", "ci", "chore"}
SUBJECT = re.compile(r"([a-z]+)(?:\([^()\s]+\))?!?: \S.*")
REVERT = re.compile(r"This reverts commit ([0-9a-f]{40})\.")
CORRECTION = re.compile(r"Changes-search-results: ([0-9a-f]{40})")
NETWORK = Path("crates/minase/nets/test-layer-stack.bin")


@dataclass(frozen=True)
class Commit:
    oid: str
    parents: tuple[str, ...]
    message: str


@dataclass(frozen=True)
class Group:
    starts: tuple[str, ...]
    ends: tuple[str, ...]
    edges: tuple[tuple[str, str], ...]


def git(root, *args):
    return subprocess.check_output(["git", "-C", root, *args], text=True, encoding="utf-8", errors="replace")


def resolve_commit(root, revision):
    return git(root, "rev-parse", "--verify", "--end-of-options", f"{revision}^{{commit}}").strip()


def read_history(root, end):
    log = git(root, "log", "--topo-order", "--reverse", "-z", "--format=tformat:%H%x00%P%x00%B", end, "--")
    fields = iter(log.removesuffix("\0").split("\0"))
    return [Commit(oid, tuple(parents.split()), message)
            for oid, parents, message in zip(fields, fields, fields, strict=True)]


def connected_groups(edges):
    neighbors = {child: set() for child in edges}
    for child, parents in edges.items():
        for parent in parents:
            neighbors[child].add(parent)
            neighbors.setdefault(parent, set()).add(child)

    groups = []
    while neighbors:
        pending = [next(iter(neighbors))]
        members = set()
        while pending:
            oid = pending.pop()
            adjacent = neighbors.pop(oid, None)
            if adjacent is not None:
                members.add(oid)
                pending.extend(adjacent - members)
        internal = tuple((parent, child) for child in sorted(members) for parent in edges.get(child, ()))
        groups.append(Group(
            tuple(sorted(members - {child for _, child in internal})),
            tuple(sorted(members - {parent for parent, _ in internal})),
            internal,
        ))
    return groups


def choose_groups(history, start_ancestors, policy_start):
    """親が先に並ぶ終了側の履歴から、比較する組と診断を得る。"""
    target = {commit.oid for commit in history} - start_ancestors
    if not target:
        return [], []
    commits = {commit.oid: commit for commit in history}

    @cache
    def ancestors(oid):
        seen = {oid}
        pending = [oid]
        while pending:
            for parent in commits[pending.pop()].parents:
                if parent not in seen:
                    seen.add(parent)
                    pending.append(parent)
        return seen

    kinds, reverts, corrected = {}, {}, set()
    policy_history, messages = set(), []

    def invalid(oid, reason, handling):
        if oid in target and oid in policy_history:
            raise ValueError(f"{oid}: {reason}")
        when = "outside range" if oid not in target else "before policy start"
        messages.append(f"{oid}: {reason}; {handling} ({when})")

    for commit in history:
        oid, parents = commit.oid, commit.parents
        if oid == policy_start or any(parent in policy_history for parent in parents):
            policy_history.add(oid)
        if len(parents) > 2:
            raise ValueError(f"{oid}: merge has {len(parents)} parents; expected two")
        if not parents and oid in target:
            raise ValueError(f"{oid}: root commit in target; the histories do not share this root")
        subject, _, body = commit.message.partition("\n")
        body_lines = body.splitlines()
        if len(parents) == 1:
            match = SUBJECT.fullmatch(subject)
            kind = match[1] if match else None
            if kind in UNCHANGED_TYPES or kind in {"feat", "fix"}:
                kinds[oid] = kind
            elif kind == "revert":
                lines = [line for line in body_lines if line.lstrip().startswith("This reverts commit")]
                ref = REVERT.fullmatch(lines[0]) if len(lines) == 1 else None
                if ref and ref[1] in ancestors(parents[0]) and commits[ref[1]].parents:
                    reverts[oid] = ref[1]
                else:
                    invalid(oid, "invalid revert target (expected one full ancestor hash)", "allowing changes")
            else:
                invalid(oid, f"invalid commit subject: {subject!r}", "allowing changes")
        for line in body_lines:
            if not re.match(r"\s*Changes-search-results\b", line):
                continue
            correction = CORRECTION.fullmatch(line)
            if (correction and kinds.get(correction[1]) in UNCHANGED_TYPES
                    and correction[1] != oid and correction[1] in ancestors(oid)):
                corrected.add(correction[1])
            else:
                invalid(oid, f"invalid correction: {line!r}", "ignoring it")

    changed, edges = {}, {}
    for commit in history:
        oid, parents = commit.oid, commit.parents
        if len(parents) == 2:
            first, second = parents
            left, right = ancestors(first), ancestors(second)
            invariant = tuple(parent for parent, introduced in ((first, right - left), (second, left - right))
                              if not any(changed[other] for other in introduced))
            if not invariant and oid in target:
                messages.append(f"{oid}: merge requires no match with either parent")
            changed[oid] = not invariant
        else:
            if oid in reverts:
                reverted = reverts[oid]
                changed[oid] = len(commits[reverted].parents) == 2 or changed[reverted]
            else:
                changed[oid] = oid in corrected or kinds.get(oid) not in UNCHANGED_TYPES
            invariant = () if changed[oid] else parents
        if oid in target:
            edges[oid] = invariant
    return connected_groups(edges), messages


def build_inputs(root, oid):
    paths = ("crates", "Cargo.toml", "Cargo.lock", ".cargo/config.toml")
    workspace = tomllib.loads(git(root, "show", f"{oid}:Cargo.toml"))["workspace"]
    extra_members = [pattern.rstrip("/") for pattern in workspace["members"] if not pattern.startswith("crates/")]
    listed = git(root, "ls-tree", "-rz", oid, "--", *(() if extra_members else paths)).removesuffix("\0").split("\0")
    if not extra_members:
        return tuple(listed)
    signature = []
    for entry in listed:
        _, name = entry.split("\t", 1)
        if (name in paths or name.startswith("crates/")
                or (name.endswith("/Cargo.toml") and any(fnmatchcase(name.removesuffix("/Cargo.toml"), pattern)
                                                         for pattern in extra_members))):
            signature.append(entry)
    return tuple(signature)


def bench_commit(root, temp, oid):
    source = temp / oid
    source.mkdir()
    archive = temp / f"{oid}.tar"
    subprocess.run(["git", "-C", root, "archive", "--output", archive, oid], check=True)
    subprocess.run(["tar", "-xf", archive, "-C", source], check=True)
    archive.unlink()
    target = source / "target"
    env = {**os.environ, "CARGO_TARGET_DIR": str(target)}
    print(f"Build {oid}", flush=True)
    subprocess.run(["nice", "-n", "19", "cargo", "build", "--locked", "--release", "--bin", "minase", "-j", "6"],
                   cwd=source, env=env, check=True)
    binary = target / "release/minase"
    net = source / NETWORK
    with net.open("rb") as file:
        sha = hashlib.file_digest(file, "sha256").hexdigest()
    results = {}
    for label, command in (
        ("alpha-beta depth 16", None),
        ("mcts nodes 1", "bench nodes 1"),
        ("mcts nodes 800 batch 1", "bench nodes 800 batch 1"),
        ("mcts nodes 800 batch 256", "bench nodes 800 batch 256"),
    ):
        print(f"Bench {oid}: {label}", flush=True)
        try:
            if command is None:
                output = run_alpha_bench(binary, 16, 1, 1, net, hash_mb=1, cwd=source)
                results[label] = validate_alpha(output, sha)
            else:
                output = run_usi(binary, [command], args=("--search", "mcts"), cwd=source)
                results[label] = validate_mcts(output)
        except subprocess.CalledProcessError as error:
            raise ValueError(f"{oid}: {label}: engine exited {error.returncode}\n{error.stdout}{error.stderr}") from error
        except ValueError as error:
            raise ValueError(f"{oid}: {label}: {error}") from error
    return results


def check_groups(root, temp, groups):
    signatures, results = {}, {}
    for group in groups:
        endpoints = tuple(dict.fromkeys((*group.starts, *group.ends)))
        description = f"starts: {', '.join(group.starts)}; ends: {', '.join(group.ends)}"
        if len(endpoints) == 1:
            print(f"{endpoints[0]}: no commit to compare")
            continue
        group_results = {}
        for oid in endpoints:
            if oid not in signatures:
                signatures[oid] = build_inputs(root, oid)
            signature = signatures[oid]
            if signature in results:
                built, output = results[signature]
                if oid != built:
                    print(f"{oid}: identical build inputs to {built}; skipping build and bench")
            else:
                output = bench_commit(root, temp, oid)
                results[signature] = (oid, output)
            group_results[oid] = output
        first, *others = endpoints
        for oid in others:
            for label, output in group_results[first].items():
                try:
                    compare_outputs(output, group_results[oid][label])
                except ValueError as error:
                    edges = "\n".join(f"  {parent} -> {child}" for parent, child in group.edges)
                    explanation = f"\ninvariant edges:\n{edges}" if edges else ""
                    raise ValueError(f"{description}{explanation}\n{label}: {first} vs {oid}: {error}") from error
        print(f"{description}: search results match")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("start", help="start commit or ref")
    parser.add_argument("end", help="end commit or ref")
    parser.add_argument("--direct", action="store_true", help="compare these two commits without reading declarations")
    args = parser.parse_args()
    try:
        root = Path(git(Path.cwd(), "rev-parse", "--show-toplevel").strip()).resolve()
        start, end = (resolve_commit(root, revision) for revision in (args.start, args.end))
        if args.direct:
            groups = [Group((start,), (end,), ())]
        else:
            groups, messages = choose_groups(read_history(root, end),
                                             set(git(root, "rev-list", start).splitlines()), POLICY_START)
            for message in messages:
                print(message)
            if not groups:
                print("No target commits")
                return 0
        temp_parent = Path(tempfile.gettempdir()).resolve()
        common_git_dir = Path(git(root, "rev-parse", "--path-format=absolute", "--git-common-dir").strip()).resolve()
        if temp_parent.is_relative_to(root) or (common_git_dir.name == ".git" and temp_parent.is_relative_to(common_git_dir.parent)):
            raise ValueError(f"temporary directory must be outside the repository: {temp_parent}")
        with tempfile.TemporaryDirectory(prefix="minase-bench-", dir=temp_parent) as directory:
            check_groups(root, Path(directory), groups)
    except (ValueError, OSError, subprocess.CalledProcessError) as error:
        print(f"Bench check failed: {error}", file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main())
