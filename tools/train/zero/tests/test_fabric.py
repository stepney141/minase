"""Fabricのプロセス数に依存しない勾配と、起動・バッチの境界を仕様から検証する。"""

import hashlib
import json
import os
from pathlib import Path
import subprocess
import sys
import unittest
from unittest.mock import patch

import torch

from minase_zero.__main__ import main
from minase_zero.train import validate_batches, training_fabric

from tests.cli import ZERO, assert_cli_error, environment, invoke_main, require_success, run_cli, run_command, train_arguments
from tests.training import resume_arguments, save_initial, tiny_data, train_config, workspace


class FabricSettingsTests(unittest.TestCase):
    def test_ddp_keeps_bucket_order_and_broadcasts_rank_zero_buffers(self):
        require_success(run_command([
            sys.executable, "-m", "torch.distributed.run", "--standalone", "--nproc-per-node", "2",
            "-m", "tests.fabric_cleanup_worker", "FabricDDPTests",
        ]))


class FabricTests(unittest.TestCase):
    def setUp(self):
        self.root = workspace(self, "minase-fabric-")

    def test_process_group_cleanup_on_success_and_exception_in_torchrun(self):
        require_success(run_command([
            sys.executable, "-m", "torch.distributed.run", "--standalone", "--nproc-per-node", "1",
            "-m", "tests.fabric_cleanup_worker", "FabricCleanupTests",
        ]))

    def test_both_ranks_clip_the_synchronized_gradient_to_the_same_limit(self):
        data = tiny_data(self.root / "tiny.mnsd", (1, 7, 14, 27, 32))
        out = self.root / "clipped"
        args = train_arguments(save_initial(self.root / "initial.pt"), out, paths=[data], batch_size=4, micro_batch_size=1)
        args[args.index("--clip-grad-norm") + 1] = "0.05"
        args[args.index("--lr") + 1] = "25"
        require_success(run_command([
            sys.executable, "-m", "torch.distributed.run", "--standalone", "--nproc-per-node", "2",
            "-m", "tests.update_worker", "synchronized-clip", str(self.root), *args,
        ]))
        first = torch.load(self.root / "clip-0.pt", weights_only=True)
        second = torch.load(self.root / "clip-1.pt", weights_only=True)
        torch.testing.assert_close(second["preclip"], first["preclip"], rtol=0, atol=0)
        # Only parameters, not BatchNorm running statistics, are synchronized by this update.
        torch.testing.assert_close(second["updated"], first["updated"], rtol=0, atol=0)
        for rank, observed in enumerate((first, second)):
            with self.subTest(rank=rank):
                self.assertGreater(observed["norm"], 0.1)
                torch.testing.assert_close(
                    [parameter.double() for parameter in observed["updated"]],
                    observed["expected"], rtol=1e-6, atol=2e-7,
                )

    def test_only_rank_zero_computes_provenance(self):
        path = tiny_data(self.root / "provenance.mnsd")
        initial = save_initial(self.root / "initial.pt")
        out = self.root / "provenance"
        original_path = f"{path.parent}/./{path.name}"
        args = train_arguments(initial, out, paths=[original_path], batch_size=2, micro_batch_size=1)
        require_success(run_command([
            sys.executable, "-m", "torch.distributed.run", "--standalone", "--nproc-per-node", "2",
            "-m", "tests.provenance_worker", "rank-measurements", *args,
        ]))
        summary = json.loads((out / "summary.json").read_text())
        provenance = summary["provenance"]
        self.assertEqual(provenance["world_size"], 2)
        self.assertEqual(provenance["files"][0]["path"], original_path)
        self.assertEqual(provenance["files"][0]["sha256"], hashlib.sha256(path.read_bytes()).hexdigest())
        self.assertEqual(provenance["init_sha256"], hashlib.sha256(initial.read_bytes()).hexdigest())
        self.assertEqual(torch.load(out / "checkpoint.pt", weights_only=True)["provenance"], provenance)
        # Rank 0 also hashes two inputs (2 s each), so its total is 6 s vs. 5 s on rank 1.
        self.assertEqual(summary["elapsed_seconds"], {"loading": 6.0, "training": 3.0, "diagnostics": 15.0})
        self.assertEqual(summary["loading_peak_rss_bytes"], 1024 * 1024)

    def test_preclip_gradients_are_independent_of_world_size(self):
        states = {}
        for n in (1, 2):
            out = self.root / f"gradients-{n}"
            out.mkdir()
            result = run_command(
                [sys.executable, "-m", "torch.distributed.run", "--standalone", "--nproc-per-node", str(n),
                 "-m", "tests.gradient_worker", str(out)],
            )
            require_success(result)
            states[n] = torch.load(out / "rank-0.pt", weights_only=True)
            for rank in range(n):
                state = torch.load(out / f"rank-{rank}.pt", weights_only=True)
                if n == 2:
                    self.assertEqual(set(state["synchronized_backwards"]), {2}, f"rank={rank}")
                for name in state["gradients"]:
                    torch.testing.assert_close(state["gradients"][name], states[n]["gradients"][name])
        for name in states[1]["gradients"]:
            with self.subTest(parameter=name):
                torch.testing.assert_close(states[1]["gradients"][name], states[2]["gradients"][name])
        torch.testing.assert_close(states[1]["loss_sums"], states[2]["loss_sums"])

    def test_two_rank_cli_rejects_indivisible_microbatch_count_before_loading(self):
        out = self.root / "train"
        args = train_arguments(self.root / "unused.pt", out, batch_size=12, micro_batch_size=4, samples=12)
        Path(args[args.index("--data-list") + 1]).unlink()
        result = run_cli(args, 2)
        # Each torchrun worker can emit its own diagnostic.
        self.assertEqual(result.returncode, 1, result.stderr)
        self.assertIn("minase_zero: microbatch count K must be a multiple of WORLD_SIZE", result.stderr)
        self.assertFalse(out.exists())


class FabricArgumentTests(unittest.TestCase):
    def setUp(self):
        self.root = workspace(self)
        self.out = self.root / "train"
        self.args = train_arguments(self.root / "unused.pt", self.out)
        self.config, _ = train_config(self.args)

    def reject_missing(self, args, flag):
        index = args.index(flag)
        assert_cli_error(self, invoke_main(main, args[:index] + args[index + 2:]), flag)
        self.assertFalse(self.out.exists())

    def test_new_and_resumed_training_require_replay_threads(self):
        for args in (self.args, resume_arguments(self.out)):
            with self.subTest(resuming="--resume" in args):
                self.reject_missing(args, "--replay-threads")

    def test_new_training_requires_microbatch_size(self):
        self.reject_missing(self.args, "--micro-batch-size")

    def test_batch_is_divisible_by_microbatch_before_loading(self):
        for batch, micro, threads, reason in (
            (15, 4, 1, "batch_size must be a multiple of micro_batch_size"),
            (0, 4, 1, "batch_size must be a positive integer"),
            (16, 0, 1, "micro_batch_size must be a positive integer"),
            (16.0, 4, 1, "batch_size must be a positive integer"),
            (16, 4.0, 1, "micro_batch_size must be a positive integer"),
            (16, 4, 0, "replay-threads must be a positive integer"),
            (16, 4, 1.0, "replay-threads must be a positive integer"),
        ):
            with self.subTest(batch=batch, micro=micro, threads=threads), self.assertRaisesRegex(ValueError, reason):
                validate_batches({**self.config, "batch_size": batch, "micro_batch_size": micro}, 1, threads)

    def test_microbatch_count_is_divisible_by_world_size(self):
        for samples in (12, "latest"):
            with self.subTest(samples=samples), self.assertRaisesRegex(
                ValueError, "microbatch count K must be a multiple of WORLD_SIZE",
            ):
                validate_batches({**self.config, "batch_size": 12, "micro_batch_size": 4, "samples": samples}, 2, 1)
        validate_batches({**self.config, "batch_size": 16, "micro_batch_size": 4, "samples": 17}, 2, 1)

    def test_train_outside_torchrun_and_missing_environment_variables_fail(self):
        args = self.args
        env = environment()
        names = ("WORLD_SIZE", "LOCAL_WORLD_SIZE", "RANK", "LOCAL_RANK")
        for name in names:
            env.pop(name, None)
        result = subprocess.run([sys.executable, "-m", "minase_zero", *args], cwd=ZERO,
                                env=env, capture_output=True, text=True, timeout=30)
        self.assertEqual(result.returncode, 1)
        self.assertIn("train must run under torchrun", result.stderr)
        complete = dict(zip(names, ("1", "1", "0", "0"), strict=True))
        for missing in names:
            with self.subTest(missing=missing), patch.dict(os.environ, complete, clear=True):
                del os.environ[missing]
                with self.assertRaisesRegex(ValueError, "torchrun.*missing.*" + missing):
                    with training_fabric("cpu", "fp32"):
                        self.fail("Fabric must not launch")
        with patch.dict(os.environ, {**complete, "WORLD_SIZE": "2"}, clear=True):
            with self.assertRaisesRegex(ValueError, "WORLD_SIZE must equal LOCAL_WORLD_SIZE"):
                with training_fabric("cpu", "fp32"):
                    self.fail("Fabric must not launch")
