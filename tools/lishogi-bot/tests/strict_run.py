#!/usr/bin/env python3
"""Run lishogi-bot tests strictly, failing on zero tests, failures, skips, or expected failures."""

from __future__ import annotations

import sys
import unittest
from pathlib import Path


def run_suite(suite: unittest.TestSuite) -> int:
    result = unittest.TextTestRunner(verbosity=2).run(suite)
    if (
        result.testsRun == 0
        or not result.wasSuccessful()
        or bool(result.skipped)
        or bool(result.expectedFailures)
        or bool(result.unexpectedSuccesses)
    ):
        return 1
    return 0


def main(argv: list[str]) -> int:
    tests_dir = Path(__file__).resolve().parent
    bot_root = tests_dir.parent
    if str(bot_root) not in sys.path:
        sys.path.insert(0, str(bot_root))

    target = argv[1] if len(argv) > 1 else "unit"
    if len(argv) > 2 or target not in {"unit", "integration", "all"}:
        print("Usage: strict_run.py [unit|integration|all]", file=sys.stderr)
        return 2

    loader = unittest.defaultTestLoader
    if target == "all":
        suite = unittest.TestSuite(
            [
                loader.discover(str(tests_dir / "unit"), top_level_dir=str(bot_root)),
                loader.discover(str(tests_dir / "integration"), top_level_dir=str(bot_root)),
            ]
        )
    else:
        suite = loader.discover(str(tests_dir / target), top_level_dir=str(bot_root))
    return run_suite(suite)


if __name__ == "__main__":
    raise SystemExit(main(sys.argv))
