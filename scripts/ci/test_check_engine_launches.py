#!/usr/bin/env python3
"""Tests for the shared minase launcher policy checker."""

import unittest
from pathlib import Path
from tempfile import TemporaryDirectory

from check_engine_launches import binary_references


class BinaryReferencesTest(unittest.TestCase):
    def setUp(self) -> None:
        directory = TemporaryDirectory()
        self.addCleanup(directory.cleanup)
        self.root = Path(directory.name)

    def source(self, name: str, text: str) -> Path:
        relative = Path(name)
        source = self.root / relative
        source.parent.mkdir(parents=True, exist_ok=True)
        source.write_text(text, encoding="utf-8")
        return relative

    def test_only_the_shared_launcher_may_reference_the_cargo_binary_key(self) -> None:
        reference = 'const BIN: &str = env!("CARGO_BIN_EXE_minase");\n'
        self.source("crates/minase/tests/common/engine.rs", reference)
        outside = self.source("crates/minase/tests/match_runner/engine.rs", "\n" + reference)
        self.assertEqual(binary_references(self.root), [(outside, 2)])

    def test_runtime_lookup_and_literal_build_paths_are_rejected(self) -> None:
        outside = self.source(
            "crates/minase/tests/launch.rs",
            'let bin = std::env::var("CARGO_BIN_EXE_minase");\n'
            'let bin = "../../target/debug/minase";\n'
            'let bin = "target/x86_64-pc-windows-gnu/release/minase.exe";\n',
        )
        self.assertEqual(binary_references(self.root), [(outside, 1), (outside, 2), (outside, 3)])

    def test_other_executables_and_non_integration_sources_are_not_checked(self) -> None:
        self.source(
            "crates/minase-trainer/tests/cli.rs",
            'let bin = env!("CARGO_BIN_EXE_minase-trainer");\n'
            'let bin = "target/debug/minase-trainer";\n',
        )
        self.source("crates/minase/src/test_support.rs", 'let bin = "target/debug/minase";\n')
        self.assertEqual(binary_references(self.root), [])


if __name__ == "__main__":
    unittest.main()
