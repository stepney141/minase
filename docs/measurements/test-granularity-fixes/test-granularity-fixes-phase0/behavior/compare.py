#!/usr/bin/env python3
"""Compare only the behavioral fields saved by capture.py."""

import argparse
from difflib import unified_diff
import json
from pathlib import Path
import sys


SECTIONS = {"protocol", "search", "teacher", "trainer"}


def load(directory):
    path = directory / "behavior.json"
    data = json.loads(path.read_text(encoding="utf-8"))
    if not isinstance(data, dict) or set(data) != SECTIONS or not all(data.values()):
        raise ValueError(f"missing behavioral results: {path}")
    return json.dumps(data, ensure_ascii=False, indent=2, sort_keys=True).splitlines(keepends=True)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("baseline", type=Path)
    parser.add_argument("candidate", type=Path)
    args = parser.parse_args()
    try:
        baseline, candidate = map(load, (args.baseline, args.candidate))
    except (OSError, ValueError) as error:
        parser.exit(2, f"{error}\n")
    if baseline == candidate:
        print("match: protocol, search, teacher, trainer")
        return 0
    print("mismatch:", file=sys.stderr)
    sys.stderr.writelines(unified_diff(baseline, candidate, str(args.baseline), str(args.candidate)))
    return 1


if __name__ == "__main__":
    raise SystemExit(main())
