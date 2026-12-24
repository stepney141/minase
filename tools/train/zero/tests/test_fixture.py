"""初期重みとONNXの同一性、および固定局面集の288局面の出力を検証する。"""

import hashlib
import json
import math
from pathlib import Path
import tempfile
import unittest

import torch

from minase_zero.fixture import evaluate_fixture
from minase_zero.net import ZeroNet
from tests.cli import COMMIT, ZERO, assert_cli_error, init_arguments, require_success, run_cli


FIXTURE = ZERO.parents[2] / "crates/minase/tests/fixtures/nn-positions.jsonl"


class FixtureTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls) -> None:
        directory = tempfile.TemporaryDirectory(prefix="minase-zero-fixture-test-")
        cls.addClassCleanup(directory.cleanup)
        cls.root = Path(directory.name)
        cls.initial = cls.root / "initial"
        require_success(run_cli(init_arguments(cls.initial, 23)))

    def test_init_is_complete_and_records_only_initialization_summary(self) -> None:
        state = torch.load(self.initial / "checkpoint.pt", weights_only=True)
        summary = json.loads((self.initial / "summary.json").read_text())
        self.assertIsNone(state["optimizer"])
        self.assertEqual(state["optimizer_steps"], 0)
        self.assertEqual((state["completed_steps"], state["total_steps"]), (0, 0))
        self.assertEqual(set(summary), {"blocks", "channels", "seed", "parameters", "network_sha256", "provenance"})
        self.assertEqual((summary["blocks"], summary["channels"], summary["seed"]), (1, 16, 23))
        with torch.random.fork_rng(devices=[]):
            torch.random.default_generator.manual_seed(23)
            network = ZeroNet(1, 16)
        torch.testing.assert_close(state["model"], network.state_dict(), rtol=0, atol=0)
        self.assertEqual(summary["parameters"], sum(parameter.numel() for parameter in network.parameters()))
        self.assertEqual(summary["provenance"]["trainer_commit"], COMMIT)
        self.assertEqual(summary["network_sha256"], hashlib.sha256((self.initial / "model.onnx").read_bytes()).hexdigest())
        repeated = self.root / "repeated"
        require_success(run_cli(init_arguments(repeated, 23)))
        self.assertEqual((repeated / "model.onnx").read_bytes(), (self.initial / "model.onnx").read_bytes())

    def test_fixture_eval_preserves_all_positions_and_legal_labels(self) -> None:
        output = self.root / "fixture.json"
        require_success(run_cli([
            "fixture-eval", "--checkpoint", str(self.initial / "checkpoint.pt"),
            "--onnx", str(self.initial / "model.onnx"),
            "--fixture", str(FIXTURE), "--out", str(output),
        ]))
        result = json.loads(output.read_text())
        fixtures = [json.loads(line) for line in FIXTURE.read_text().splitlines()]
        self.assertEqual(result["network_sha256"], hashlib.sha256((self.initial / "model.onnx").read_bytes()).hexdigest())
        self.assertEqual(result["backend"], "pytorch")
        self.assertEqual(result["batch"], 288)
        self.assertEqual(len(result["positions"]), 288)
        for actual, fixture in zip(result["positions"], fixtures):
            self.assertEqual(actual["sfen"], fixture["sfen"])
            self.assertEqual([move[0] for move in actual["moves"]], [move[4] for move in fixture["moves"]])
            self.assertTrue(0 <= actual["value"] <= 1)
            self.assertTrue(all(math.isfinite(move[1]) for move in actual["moves"]))

        class KnownOutputs(torch.nn.Module):
            def forward(self, inputs):
                first, second = inputs.flatten(1)[:, [0, 144]].unbind(dim=1)
                policy = 10 * first[:, None] + 20 * second[:, None] + torch.arange(35_856)
                value = (first / 4 + 3 * second / 4)[:, None]
                return policy, value

        # The two positions activate different planes. A common legal label
        # distinguishes rows, and two different labels distinguish columns.
        fixture_path = self.root / "known-outputs.jsonl"
        fixture_path.write_text("\n".join(json.dumps(position) for position in (
            {"sfen": fixtures[0]["sfen"], "input": [0], "moves": [[0, 0, 0, 0, 3], [0, 0, 0, 0, 7]]},
            {"sfen": fixtures[1]["sfen"], "input": [144], "moves": [[0, 0, 0, 0, 7], [0, 0, 0, 0, 3]]},
        )), encoding="utf-8")
        self.assertEqual(evaluate_fixture(KnownOutputs(), fixture_path, b"")["positions"], [
            {"sfen": fixtures[0]["sfen"], "value": 0.25, "moves": [[3, 13.0], [7, 17.0]]},
            {"sfen": fixtures[1]["sfen"], "value": 0.75, "moves": [[7, 27.0], [3, 23.0]]},
        ])

    def test_other_weights_are_rejected_before_output(self) -> None:
        state = torch.load(self.initial / "checkpoint.pt", weights_only=True)
        state["model"]["value_head.6.bias"][0] += 1
        different = self.root / "different.pt"
        torch.save(state, different)
        output = self.root / "mismatch.json"
        result = run_cli([
            "fixture-eval", "--checkpoint", str(different),
            "--onnx", str(self.initial / "model.onnx"),
            "--fixture", str(self.root / "unused.jsonl"), "--out", str(output),
        ])
        assert_cli_error(self, result, "weights are not identical")
        self.assertFalse(output.exists())


if __name__ == "__main__":
    unittest.main()
