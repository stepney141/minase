#!/usr/bin/env python3
"""Tests for associating typed clock diagnostics with approved Rust scopes."""

from collections import Counter
from textwrap import dedent
import unittest

from check_clock_exceptions import Occurrence, actual, approved, differences


PATH = "crates/minase/src/example.rs"
NOW = "std::time::Instant::now"
SLEEP = "std::thread::sleep"
EXPECT = '#[expect(clippy::disallowed_methods, reason = "Record the invocation time")]'


def occurrence(source: bytes, at: bytes, operation: str) -> Occurrence:
    start = source.index(at)
    return Occurrence(PATH, start, start + len(at), source[:start].count(b"\n") + 1, operation)


class ClockExceptionsTest(unittest.TestCase):
    def test_renumbering_and_formatting_leave_the_qualified_inventory_unchanged(self) -> None:
        sources = (
            f'impl<T> Job<T> {{ {EXPECT} fn start() {{ let t = Instant::now(); }} }}',
            dedent('''\
                // 無関係な行を追加しても、位置の変化は一覧に影響しない。
                impl<T> Job< T > {
                    #[expect(
                        clippy::disallowed_methods,
                        reason = "Record the invocation time",
                    )]
                    fn start() {
                        let t = Instant::now();
                    }
                }
            '''),
        )
        expected = Counter({(PATH, "Job<T>::start", NOW): 1})
        for text in sources:
            source = text.encode()
            actual_counts, errors = actual({PATH: source}, {occurrence(source, b"Instant::now", NOW)})
            self.assertEqual(errors, [])
            self.assertEqual(differences(expected, actual_counts), [])

    def test_moving_an_identical_approved_statement_changes_the_function(self) -> None:
        source = f"fn other() {{ {EXPECT} let started = Instant::now(); }}".encode()
        observed, errors = actual({PATH: source}, {occurrence(source, b"Instant::now", NOW)})
        self.assertEqual(errors, [])
        self.assertCountEqual(
            differences(Counter({(PATH, "start", NOW): 1}), observed),
            [f"- {PATH}\tstart\t{NOW}\t1", f"+ {PATH}\tother\t{NOW}\t1"],
        )

    def test_additional_call_inside_an_approved_statement_is_rejected(self) -> None:
        source = f"fn start() {{ {EXPECT} let started = {{ nap(); Instant::now() }}; }}".encode()
        observed, errors = actual({PATH: source}, {
            occurrence(source, b"nap", SLEEP), occurrence(source, b"Instant::now", NOW),
        })
        self.assertRegex(errors[0], "expected one operation, found 2")
        self.assertEqual(
            differences(Counter({(PATH, "start", NOW): 1}), observed),
            [f"+ {PATH}\tstart\t{SLEEP}\t1"],
        )

    def test_a_second_local_exception_for_the_same_operation_changes_the_count(self) -> None:
        source = f"fn start() {{ {EXPECT} let a = clock_a(); {EXPECT} let b = clock_b(); }}".encode()
        observed, errors = actual({PATH: source}, {
            occurrence(source, b"clock_a", NOW), occurrence(source, b"clock_b", NOW),
        })
        self.assertEqual(errors, [])
        self.assertEqual(differences(Counter({(PATH, "start", NOW): 1}), observed), [
            f"- {PATH}\tstart\t{NOW}\t1", f"+ {PATH}\tstart\t{NOW}\t2",
        ])

    def test_deleting_an_exception_requires_removing_the_matching_row(self) -> None:
        observed, errors = actual({PATH: b"fn start() {}"}, set())
        self.assertEqual(errors, [])
        self.assertEqual(differences(Counter({(PATH, "start", NOW): 1}), observed), [
            f"- {PATH}\tstart\t{NOW}\t1",
        ])

    def test_a_call_outside_an_approved_let_is_rejected(self) -> None:
        for between, line in ((" ", 2), ("\n    ", 3)):
            with self.subTest(line=line):
                source = f"fn start() {{\n    {EXPECT} let t = clock();{between}nap();\n}}".encode()
                _, errors = actual({PATH: source}, {
                    occurrence(source, b"clock", NOW), occurrence(source, b"nap", SLEEP),
                })
                self.assertEqual(len(errors), 1, errors)
                self.assertIn(f"{PATH}:{line}:", errors[0])
                self.assertIn(SLEEP, errors[0])

    def test_broad_or_unreasoned_exceptions_are_rejected(self) -> None:
        for text, error in (
            (f"{EXPECT} mod broad {{ fn start() {{}} }}", "scope"),
            ('#![allow(clippy::disallowed_methods, reason = "bulk")] fn start() {}', "local"),
            ('#[expect(clippy::disallowed_methods)] fn start() {}', "reason"),
            ('#[expect(clippy::disallowed_methods, reason = " ")] fn start() {}', "reason"),
        ):
            with self.subTest(text=text), self.assertRaisesRegex(ValueError, error):
                actual({PATH: text.encode()}, set())

    def test_core_may_not_exempt_even_one_function(self) -> None:
        with self.assertRaisesRegex(ValueError, "minase-core must not have clock exceptions"):
            actual({"crates/minase-core/tests/clock.rs": f"{EXPECT} fn start() {{}}".encode()}, set())

    def test_duplicate_inventory_rows_are_rejected(self) -> None:
        row = f"{PATH}\tstart\t{NOW}\t1\n"
        with self.assertRaisesRegex(ValueError, "duplicate inventory row"):
            approved("path\tfunction\toperation\tcount\n" + row + row)


if __name__ == "__main__":
    unittest.main()
