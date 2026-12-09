#!/usr/bin/env python3
"""Compare approved (attribute text, immediately following statement/item text) pairs."""

import argparse
from collections import Counter
import json
from pathlib import Path
import sys

from exception_source import sites


def actual(root):
    return Counter((site.attr, site.scope) for site in sites(root))


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("root", type=Path)
    parser.add_argument("approved", type=Path)
    args = parser.parse_args()
    try:
        expected = Counter(map(tuple, json.loads(args.approved.read_text())))
        observed = actual(args.root)
        if observed == expected:
            print(f"shape2: {observed.total()} rows match")
            return 0
        for sign, rows in (("-", expected - observed), ("+", observed - expected)):
            for row, count in sorted(rows.items()):
                print(f"shape2 {sign}{count} {row!r}", file=sys.stderr)
        return 1
    except ValueError as error:
        print(f"shape2: {error}", file=sys.stderr)
        return 1


if __name__ == "__main__":
    sys.exit(main())
