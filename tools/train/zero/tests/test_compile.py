"""順伝播のコンパイル、保存形式、および勾配の比較を指示書の条件から検証する。

1サイクルの学習と最終診断を終えてもコンパイルは1回で、保存する鍵はinitと一致する。
CPUでの比較は4通りともfp32なので、コンパイルの有無が同じ2つの勾配は等しくなる。
"""

import hashlib
import json
import math
from pathlib import Path
import subprocess
import struct
import sys
import tempfile
import unittest

import torch
import torch._inductor.config

from minase_zero.net import ZeroNet
from minase_zero.train import compile_training, compiled_forward_context

from tests.cli import ZERO, environment, init_arguments, require_success, run_cli, run_command
from tests.test_replay_buffer import reference_sample
from tests.training import SHORT_ORDER, order_digest, workspace


SCRIPT = ZERO.parents[2] / "docs/measurements/alphazero-multi-gpu/compile-gradients.py"


class CompilationSettingsTests(unittest.TestCase):
    def test_compilation_keeps_rounding_and_determinism_enabled_for_later_backward(self):
        with torch._inductor.config.patch(emulate_precision_casts=False, deterministic=False):
            compile_training(ZeroNet(1, 4))
            self.assertIs(torch._inductor.config.emulate_precision_casts, True)
            self.assertIs(torch._inductor.config.deterministic, True)
            with compiled_forward_context():
                self.assertIs(torch._inductor.config.emulate_precision_casts, True)
                self.assertIs(torch._inductor.config.deterministic, True)
            # 逆伝播は順伝播の文脈を抜けてから初めてコンパイルされる。
            self.assertIs(torch._inductor.config.emulate_precision_casts, True)
            self.assertIs(torch._inductor.config.deterministic, True)


class CompileTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        directory = tempfile.TemporaryDirectory(prefix="minase-compile-")
        cls.addClassCleanup(directory.cleanup)
        cls.root = Path(directory.name)
        run = run_command([sys.executable, "-m", "tests.compile_worker", str(cls.root)])
        require_success(run)
        cls.saved_updates = [line.split()[0] for line in run.stderr.splitlines() if line.startswith("steps=")]

    def test_two_updates_and_all_diagnostics_share_the_compilation_budget(self):
        counts = json.loads((self.root / "compile-count.json").read_text())
        self.assertEqual(counts["unique_graphs"], 1)
        self.assertEqual(counts["graph_breaks"], 0)
        self.assertIs(counts["reapply_compile"], False)
        self.assertIs(counts["emulate_precision_casts"], True)
        # 順伝播と遅延コンパイルされる逆伝播の両方で、両設定が有効である。
        expected_settings = {"deterministic": True, "emulate_precision_casts": True}
        self.assertEqual(counts["compilation_settings"], [expected_settings, expected_settings])
        summary = json.loads((self.root / "trained/summary.json").read_text())
        checkpoint = torch.load(self.root / "trained/checkpoint.pt", weights_only=True)
        for record in (checkpoint, summary):
            self.assertEqual((record["training_count"], record["validation_count"]), (12, 3))
            self.assertEqual((record["completed_steps"], record["total_steps"], record["positions_seen"]), (3, 3, 12))
            self.assertEqual(record["data_order_sha256"], order_digest(SHORT_ORDER[:13], 4))
            for sampling in (record, record["config"]):
                self.assertEqual(sampling["latest_data"], [str(self.root / "latest.mnsd")])
                self.assertEqual((sampling["samples"], sampling["sample_count"]), ("latest", 13))
                self.assertEqual(sampling["replay_buffer_training_count"], 16)
                self.assertEqual(sampling["file_training_counts"], [3, 13])
                self.assertEqual(sampling["sample_sha256"], hashlib.sha256(struct.pack("<13q", *SHORT_ORDER[:13])).hexdigest())
            self.assertEqual([point["completed_steps"] for point in record["learning_curve"]], [2, 3])
        self.assertEqual(self.saved_updates, ["steps=2/3", "steps=3/3"])
        self.assertGreater(summary["loading_peak_rss_bytes"], 0)
        self.assertEqual(set(summary["diagnostics"]),
                         {"training_sample", "latest_training_sample", "validation"})
        self.assertTrue((self.root / "trained/model.onnx").is_file())

    def test_checkpoint_uses_original_keys_and_updated_weights_after_multiple_updates(self):
        initial = torch.load(self.root / "initial.pt", weights_only=True)["model"]
        trained = torch.load(self.root / "trained/checkpoint.pt", weights_only=True)["model"]
        self.assertEqual(set(trained), set(initial))
        # SGD updates the value head's learned bias; running BN buffers cannot change it.
        key = "value_head.6.bias"
        self.assertFalse(torch.equal(trained[key], initial[key]), key)
        for key in initial:
            with self.subTest(key=key):
                self.assertEqual(trained[key].shape, initial[key].shape)
                if key.endswith("num_batches_tracked"):
                    self.assertEqual(trained[key].item(), 6)

    def test_final_diagnostics_distinguish_latest_from_replay_history(self):
        summary = json.loads((self.root / "trained/summary.json").read_text())
        self.assertEqual({name: (record["games"], record["game_count"], record["position_count"])
                          for name, record in summary["diagnostics"].items()}, {
            "training_sample": ([{"seed": 11, "game": 13}, {"seed": 22, "game": 32}], 2, 2),
            "latest_training_sample": ([{"seed": 22, "game": 32}], 1, 1),
            "validation": ([{"seed": 22, "game": 6}, {"seed": 22, "game": 8}], 2, 3),
        })


class GradientToolTests(unittest.TestCase):
    def test_gradient_tool_writes_cpu_results_from_init_and_an_external_directory(self):
        root = workspace(self)
        initial = root / "initial"
        require_success(run_cli(init_arguments(initial, 23)))
        out = root / "gradients.json"
        # プロジェクト外から起動し、uvに学習器の作業ディレクトリを指定する。
        result = subprocess.run([
            "uv", "run", "--frozen", "--directory", str(ZERO), "python", str(SCRIPT),
            "--checkpoint", str(initial / "checkpoint.pt"),
            "--data", str(ZERO / "fixtures/zero-selfplay-small.mnsd"),
            "--micro-batch-size", "4", "--seed", "42", "--device", "cpu", "--out", str(out),
        ], cwd=root, env=environment(), capture_output=True, text=True, timeout=180)
        require_success(result)
        actual = json.loads(out.read_text())
        self.assertEqual(actual["device"], "cpu")
        self.assertEqual(actual["precision"], "fp32")
        self.assertTrue(actual["cpu_smoke_test"])
        self.assertIn("all four runs use fp32", actual["precision_note"])
        self.assertEqual(actual["micro_batch_size"], 4)
        self.assertEqual(actual["seed"], 42)
        # records::Readerの各局の採用数をis_validationで分けた訓練側3808件から抽出する。
        self.assertEqual(actual["sample_indices"], reference_sample(3808, 3808, 42)[:4])
        self.assertEqual(actual["pytorch_version"], str(torch.__version__))
        self.assertIs(actual["emulate_precision_casts"], True)
        self.assertIs(actual["deterministic"], True)
        self.assertTrue(actual["device_name"])
        self.assertEqual(actual["value_lambda"], 0.333)
        self.assertEqual(actual["value_lambda_source"], "init measurement condition")
        self.assertEqual(set(actual["gradient_norms"]), {"eager", "compiled", "eager_fp32", "compiled_fp32"})
        for norm in actual["gradient_norms"].values():
            self.assertTrue(math.isfinite(norm))
            self.assertGreater(norm, 0)
        self.assertEqual(actual["gradient_norms"]["eager"], actual["gradient_norms"]["eager_fp32"])
        self.assertEqual(actual["gradient_norms"]["compiled"], actual["gradient_norms"]["compiled_fp32"])
        self.assertEqual(actual["relative_error_bf16_fp32"], 0)
        self.assertTrue(math.isfinite(actual["relative_error_compile"]))
        self.assertGreaterEqual(actual["relative_error_compile"], 0)
        self.assertEqual(actual["relative_error_compile_fp32"], actual["relative_error_compile"])
        self.assertEqual(actual["acceptance_condition"], "relative_error_compile < relative_error_bf16_fp32")
        self.assertFalse(actual["acceptance_applicable"])
        self.assertFalse(actual["acceptance_passed"])


if __name__ == "__main__":
    unittest.main()
