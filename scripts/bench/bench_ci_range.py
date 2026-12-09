#!/usr/bin/env python3
"""GitHub Actionsのイベントから親比較の開始と終了を選ぶ。"""

import json
import os
from pathlib import Path
import subprocess
import sys

from check_bench_unchanged import git, resolve_commit


def select_range(root, event_name, event, sha):
    if event_name == "workflow_dispatch" or (event_name == "push" and event["deleted"]):
        return None
    if event_name not in {"push", "pull_request"}:
        raise ValueError(f"unsupported GitHub event: {event_name}")
    end = resolve_commit(root, sha)
    if event_name == "pull_request":
        head = resolve_commit(root, event["pull_request"]["head"]["sha"])
        parents = git(root, "show", "-s", "--format=%P", end).split()
        if len(parents) != 2 or parents.count(head) != 1:
            raise ValueError(f"expected checkout {end} to be a two-parent merge of PR head {head}")
        return next(parent for parent in parents if parent != head), end

    if event["created"]:
        if not event["ref"].startswith("refs/heads/release/"):
            raise ValueError(f"new branch is not a release branch: {event['ref']}")
        master = resolve_commit(root, "refs/remotes/origin/master")
        result = subprocess.run(["git", "-C", root, "merge-base", "--all", master, end],
                                check=False, capture_output=True, text=True)
        if result.returncode not in (0, 1):
            result.check_returncode()
        bases = result.stdout.split()
        if len(bases) != 1:
            raise ValueError(f"expected one merge base with master for {end}, found {len(bases)}")
        return bases[0], end

    before = resolve_commit(root, event["before"])
    status = subprocess.run(["git", "-C", root, "merge-base", "--is-ancestor", before, end], check=False)
    if status.returncode == 1:
        raise ValueError(f"push rewrites history: {before} is not an ancestor of {end}")
    status.check_returncode()
    return before, end


def main():
    try:
        with Path(os.environ["GITHUB_EVENT_PATH"]).open(encoding="utf-8") as file:
            event = json.load(file)
        selected = select_range(Path.cwd(), os.environ["GITHUB_EVENT_NAME"], event, os.environ["GITHUB_SHA"])
        if selected is not None:
            print(*selected)
    except (ValueError, KeyError, OSError, subprocess.CalledProcessError) as error:
        print(f"Cannot select bench range: {error}", file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main())
