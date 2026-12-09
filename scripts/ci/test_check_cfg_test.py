#!/usr/bin/env python3
"""Tests for the policy on Rust's test cfg."""

import unittest
from pathlib import Path
from tempfile import TemporaryDirectory
from textwrap import dedent

from check_cfg_test import test_cfg_uses, violations


class CfgTest(unittest.TestCase):
    def assert_rejected(self, source: str, line: int = 1) -> None:
        self.assertEqual([n for n, reason in test_cfg_uses(source) if reason is not None], [line])

    def assert_allowed(self, source: str) -> None:
        self.assertEqual([n for n, reason in test_cfg_uses(source) if reason is not None], [])

    def test_cfg_test_requires_a_module_declaration(self) -> None:
        cases = {
            'function': ('#[cfg(test)] fn f() {}', 1),
            'use': ('#[cfg(test)] use std::io;', 1),
            'field': ('struct S {\n    #[cfg(test)] field: u8,\n}', 2),
            'impl': ('#[cfg(test)] impl S {}', 1),
            'expression statement': ('fn f() {\n    #[cfg(test)] g();\n}', 2),
            'raw identifiers': ('#[r#cfg(r#test)] fn f() {}', 1),
            'all': ('#[cfg(all(test, feature = "x"))] fn f() {}', 1),
            'any': ('#[cfg(any(test, feature = "x"))] fn f() {}', 1),
            'multiline': ('\n#[cfg(\n test\n)]\nfn f() {}', 2),
            'intervening item': ('#[cfg(test)] fn f(); mod sub;', 1),
        }
        for name, (source, line) in cases.items():
            with self.subTest(name=name):
                self.assert_rejected(source, line)

    def test_module_must_be_excluded_under_every_production_assignment(self) -> None:
        for condition in [
            'not(test)',
            'any(test, feature = "native")',
            'any(test, not(feature = "native"))',
            'any(test, not(feature = "test-util"))',
            'any(test, all(unix, not(debug_assertions)))',
        ]:
            with self.subTest(condition=condition):
                self.assert_rejected(f'#[cfg({condition})] mod helpers;')

    def test_inner_test_cfg_is_rejected_even_before_a_module(self) -> None:
        for source in [
            '#![cfg(test)]\nfn f() {}',
            '#![cfg(test)]\nmod sub;',
            '#![cfg_attr(feature = "x", cfg(test))]\nmod sub;',
        ]:
            with self.subTest(source=source):
                self.assert_rejected(source)

    def test_outer_cfg_attr_rejects_test_in_condition_or_attribute(self) -> None:
        for attribute in [
            'cfg_attr(test, derive(Clone))',
            'cfg_attr(not(test), allow(dead_code))',
            'cfg_attr(feature = "x", cfg(test))',
        ]:
            with self.subTest(attribute=attribute):
                self.assert_rejected(f'#[{attribute}] fn f() {{}}')

    def test_cfg_macro_rejects_test(self) -> None:
        for invocation in ['cfg!(test)', 'cfg![test]', 'cfg!{test}', 'r#cfg!(r#test)']:
            with self.subTest(invocation=invocation):
                self.assert_rejected(f'fn f() {{\n    let test_build = {invocation};\n}}', 2)

    def test_checker_resumes_after_rust_tokens(self) -> None:
        cases = {
            'lifetime': "fn g<'a>(s: &'a str) -> &'a str { s }",
            'label': "fn g() { 'outer: loop { break 'outer; } }",
            'double quote character': r'''const QUOTE: char = '"';''',
            'escaped apostrophe character': r"const APOSTROPHE: char = '\'';",
            'raw string': 'const S: &str = r#"\n#[cfg(test)] \""#;',
            'nested block comment': '/* /* */ #[cfg(test)] */',
        }
        for name, prefix in cases.items():
            with self.subTest(name=name):
                self.assert_rejected(prefix + '\n#[cfg(test)] fn f() {}', prefix.count('\n') + 2)

    def test_test_only_child_module_declarations_are_allowed(self) -> None:
        for source in [
            '#[cfg(test)] mod tests;',
            '#[cfg(test)] mod tests { fn f() {} }',
            '#[cfg(test)] pub(crate) mod test_support;',
            '#[cfg(test)]\n#[path = "main/tests.rs"]\nmod tests;',
            '#[cfg(all(test, feature = "native"))] mod tests;',
            '#[cfg(any(test, feature = "test-util"))] pub mod test_util;',
            '#[cfg(any(test, all(unix, not(unix))))] pub(in crate) mod test_support;',
            '#[cfg(any(test, all(feature = "native", not(feature = r"native"))))] mod tests;',
            r'#[cfg(any(test, feature = "test\x2dutil"))] mod tests;',
            r'#[cfg(any(test, feature = "test\u{2__d_}util"))] mod tests;',
        ]:
            with self.subTest(source=source):
                self.assert_allowed(source)

    def test_unrelated_configuration_is_allowed(self) -> None:
        self.assert_allowed(dedent('''\
            #![cfg(feature = "tuning")]
            #[cfg(feature = "test-util")] fn f() {}
            #[cfg(testing)] fn g() {}
            #[cfg(test́)] fn h() {}
            #[cfg(feature = "test")] fn i() {}
            fn j<'test>() { let _ = cfg!(testing); }
        '''))

    def test_apparent_cfg_in_comments_and_literals_is_ignored(self) -> None:
        self.assert_allowed(dedent('''\
            // #[cfg(test)] cfg!(test)
            /* #[cfg(test)] /* #![cfg(test)] */ cfg!(test) */
            const TEXT: &str = "#[cfg(test)] cfg!(test)";
            const RAW: &str = r##"#[cfg(test)] "# cfg!(test)"##;
            const BYTES: &[u8] = b"#[cfg(test)] cfg!(test)";
            const RAW_BYTES: &[u8] = br#"#[cfg(test)] cfg!(test)"#;
        '''))

    def test_scan_reports_paths_only_for_rust_sources_under_crates(self) -> None:
        with TemporaryDirectory() as directory:
            root = Path(directory)
            selected = Path('crates/sample/examples/nested/sample.rs')
            for relative in [selected, Path('crates/sample/input.txt'), Path('outside.rs')]:
                source = root / relative
                source.parent.mkdir(parents=True, exist_ok=True)
                source.write_text('\n#[cfg(test)] fn f() {}', encoding='utf-8')
            self.assertEqual([(p, n) for p, n, _ in violations(root)], [(selected, 2)])


if __name__ == '__main__':
    unittest.main()
