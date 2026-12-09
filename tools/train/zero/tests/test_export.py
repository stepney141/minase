"""同じ機械でのONNX再書き出しの一致と、既存の出力の保全を確かめる。"""

import hashlib
import json
from pathlib import Path
import tempfile
import unittest

from minase_zero.__main__ import main
from minase_zero.train import export_checkpoint
from tests.cli import COMMIT, assert_cli_error, invoke_main, require_success, run_cli
from tests.training import workspace


class ExportTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls) -> None:
        directory = tempfile.TemporaryDirectory(prefix="minase-zero-export-test-")
        cls.addClassCleanup(directory.cleanup)
        cls.root = Path(directory.name)
        cls.initial = cls.root / "initial"
        require_success(run_cli([
            "init", "--blocks", "1", "--channels", "8", "--seed", "23",
            "--out-dir", str(cls.initial), "--trainer-commit", COMMIT,
        ]))

    def test_export_matches_init_bytes_and_reports_written_checksum(self) -> None:
        output = self.root / "exported.onnx"
        result = run_cli([
            "export-onnx", "--checkpoint", str(self.initial / "checkpoint.pt"),
            "--out", str(output),
        ])
        require_success(result)
        self.assertEqual(output.read_bytes(), (self.initial / "model.onnx").read_bytes())
        self.assertEqual(len(result.stdout.splitlines()), 1)
        self.assertEqual(json.loads(result.stdout), {
            "network_sha256": hashlib.sha256(output.read_bytes()).hexdigest(),
        })


class ExportArgumentTests(unittest.TestCase):
    def setUp(self):
        self.root = workspace(self)

    def test_existing_output_is_preserved_without_a_checkpoint(self) -> None:
        output = self.root / "existing.onnx"
        output.write_bytes(b"preserve this file")
        missing = self.root / "missing.pt"
        with self.assertRaisesRegex(ValueError, "output already exists"):
            export_checkpoint(missing, output)
        result = invoke_main(main, ["export-onnx", "--checkpoint", str(missing), "--out", str(output)])
        assert_cli_error(self, result, "output already exists")
        self.assertEqual(result.stdout, "")
        self.assertEqual(output.read_bytes(), b"preserve this file")

    def test_export_checkpoint_and_output_are_required(self) -> None:
        output = self.root / "missing-checkpoint.onnx"
        for flag, arguments in (
            ("--out", ["--checkpoint", str(self.root / "unused.pt")]),
            ("--checkpoint", ["--out", str(output)]),
        ):
            with self.subTest(missing=flag):
                assert_cli_error(self, invoke_main(main, ["export-onnx", *arguments]), flag)
                self.assertFalse(output.exists())


if __name__ == "__main__":
    unittest.main()
