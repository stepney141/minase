#!/usr/bin/env python3
"""Compare approved (path, function, operation, count) rows with typed Clippy output."""

import argparse
from collections import Counter, defaultdict
import json
from pathlib import Path
import sys

from exception_source import sites


def typed_diagnostics(log):
    hits = set()
    finished = None
    with log.open() as file:
        for line in file:
            event = json.loads(line)
            if event["reason"] == "build-finished":
                finished = event["success"]
            if event["reason"] != "compiler-message":
                continue
            message = event["message"]
            if (message["code"] or {}).get("code") != "clippy::disallowed_methods":
                continue
            operation = message["message"].split("`")[1]
            for span in message["spans"]:
                if span["is_primary"]:
                    hits.add((span["file_name"], span["byte_start"], operation))
    if finished is not True:
        raise ValueError(f"{log}: a successful --force-warn Clippy run is required")
    return hits


def actual(root, logs):
    by_path = defaultdict(list)
    for path, offset, operation in set.union(*(typed_diagnostics(log) for log in logs)):
        by_path[path].append((offset, operation))
    counts = Counter()
    for site in sites(root):
        hits = [operation for offset, operation in by_path[site.path] if site.start <= offset < site.end]
        if not hits:
            raise ValueError(f"{site.path}:{site.function}: exception has no typed diagnostics")
        for operation in hits:
            counts[site.path, site.function, operation] += 1
    return [list(key) + [n] for key, n in sorted(counts.items())]


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("root", type=Path)
    parser.add_argument("approved", type=Path)
    parser.add_argument("diagnostics", nargs="+", type=Path)
    args = parser.parse_args()
    try:
        observed = actual(args.root, args.diagnostics)
        expected = json.loads(args.approved.read_text())
        if observed == expected:
            print(f"shape1: {len(observed)} rows match")
            return 0
        for sign, rows in (("-", [row for row in expected if row not in observed]),
                           ("+", [row for row in observed if row not in expected])):
            for row in rows:
                print(f"shape1 {sign} {row}", file=sys.stderr)
        return 1
    except ValueError as error:
        print(f"shape1: {error}", file=sys.stderr)
        return 1


if __name__ == "__main__":
    sys.exit(main())
