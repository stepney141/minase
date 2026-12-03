"""Time unittest's class setup and test bodies without timing per-test fixtures."""

import csv
import sys
import unittest
from collections import defaultdict
from pathlib import Path
from time import monotonic_ns
from unittest.mock import patch


def time_suite(destination: Path) -> bool:
    rows = []

    def record(kind, name, operation, *args):
        started = monotonic_ns()
        try:
            return operation(*args)
        finally:
            rows.append((kind, name, monotonic_ns() - started))

    def cases(suite):
        for item in suite:
            if isinstance(item, unittest.TestSuite):
                yield from cases(item)
            else:
                yield item

    def call_test(case, method):
        return record("test_body", case.id(), original_call, case, method)

    def class_setup(operation, name):
        def run(cls):
            return record("class_setup", name, operation)

        return classmethod(run)

    started = monotonic_ns()
    suite = unittest.defaultTestLoader.discover("tests", top_level_dir=".")
    classes = dict.fromkeys(type(case) for case in cases(suite))
    setups = [(cls, cls.setUpClass) for cls in classes if cls.setUpClass.__func__ is not unittest.TestCase.setUpClass.__func__]
    original_call = unittest.TestCase._callTestMethod
    for cls, setup in setups:
        cls.setUpClass = class_setup(setup, f"{cls.__module__}.{cls.__qualname__}")
    with patch.object(unittest.TestCase, "_callTestMethod", call_test):
        result = unittest.TextTestRunner(verbosity=2).run(suite)
    elapsed = monotonic_ns() - started
    totals = defaultdict(int)
    for kind, _, duration in rows:
        totals[kind] += duration
    rows.extend((kind, "TOTAL", totals[kind]) for kind in ("class_setup", "test_body"))
    rows.append(("suite", "TOTAL", elapsed))
    with destination.open("w", newline="") as output:
        writer = csv.writer(output, delimiter="\t", lineterminator="\n")
        writer.writerow(("kind", "name", "seconds"))
        writer.writerows((kind, name, f"{ns / 1e9:.9f}") for kind, name, ns in rows)
    return result.wasSuccessful()


if __name__ == "__main__":
    sys.exit(not time_suite(Path(sys.argv[1])))
