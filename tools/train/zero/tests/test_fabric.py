"""Fabricのプロセス数に依存しない勾配と、起動・バッチの境界を仕様から検証する。"""

import hashlib
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest
from unittest.mock import patch

import torch

from minase_zero.__main__ import main
from minase_zero.train import training_fabric

from tests.cli import (ZERO, assert_cli_error, environment, init_arguments, invoke_main, isolated_cpu_fabric,
                       require_success, run_cli, run_command, set_training_data, train_arguments)
from tests.test_data import single_game, write_small


class FabricSettingsTests(unittest.TestCase):
    def test_ddp_keeps_bucket_order_and_broadcasts_rank_zero_buffers(self):
        require_success(run_command([
            sys.executable, "-m", "torch.distributed.run", "--standalone", "--nproc-per-node", "2",
            "-m", "tests.fabric_cleanup_worker", "FabricDDPTests",
        ]))


class FabricTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        directory = tempfile.TemporaryDirectory(prefix="minase-fabric-")
        cls.addClassCleanup(directory.cleanup)
        cls.root = Path(directory.name)
        cls.initial = cls.root / "initial"
        require_success(run_cli(init_arguments(cls.initial, 23)))

    def test_process_group_cleanup_on_success_and_exception_in_torchrun(self):
        require_success(run_command([
            sys.executable, "-m", "torch.distributed.run", "--standalone", "--nproc-per-node", "1",
            "-m", "tests.fabric_cleanup_worker", "FabricCleanupTests",
        ]))

    def test_microbatch_and_replay_threads_are_required_in_their_respective_commands(self):
        output = self.root / "arguments"
        args = train_arguments(self.initial / "checkpoint.pt", output)
        for flag in ("--micro-batch-size", "--replay-threads"):
            missing = args.copy()
            index = missing.index(flag)
            del missing[index:index + 2]
            with self.subTest(flag=flag):
                assert_cli_error(self, invoke_main(main, missing), flag)
                self.assertFalse(output.exists())
        resume = self.root / "resume"
        arguments = ["train", "--resume", str(resume), "--device", "cpu", "--lr", "0.01"]
        assert_cli_error(self, invoke_main(main, arguments), "--replay-threads")
        self.assertFalse(resume.exists())

    def test_only_rank_zero_computes_provenance(self):
        path = self.root / "provenance.mnsd"
        # Seed 20261038: games 7 and 14 are training diagnostics, game 1 is validation.
        write_small(path, [single_game(game, 0, 0, 123, (65535,)) for game in (1, 7, 14)], "lishogi")
        initial = self.initial / "checkpoint.pt"
        out = self.root / "provenance"
        args = train_arguments(initial, out)
        set_training_data(args, [str(path)])
        for flag, value in (("--latest-data", str(path)), ("--batch-size", "2"), ("--micro-batch-size", "1")):
            args[args.index(flag) + 1] = value
        require_success(run_command([
            sys.executable, "-m", "torch.distributed.run", "--standalone", "--nproc-per-node", "2",
            "-m", "tests.provenance_worker", *args,
        ]))
        summary = json.loads((out / "summary.json").read_text())
        provenance = summary["provenance"]
        self.assertEqual(provenance["world_size"], 2)
        self.assertEqual(provenance["files"][0]["sha256"], hashlib.sha256(path.read_bytes()).hexdigest())
        self.assertEqual(provenance["init_sha256"], hashlib.sha256(initial.read_bytes()).hexdigest())
        self.assertEqual(torch.load(out / "checkpoint.pt", weights_only=True)["provenance"], provenance)
        self.assertEqual(summary["elapsed_seconds"], {"loading": 2.0, "training": 3.0, "diagnostics": 15.0})
        self.assertGreater(summary["loading_peak_rss_bytes"], 0)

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
                for name in state["gradients"]:
                    torch.testing.assert_close(state["gradients"][name], states[n]["gradients"][name])
        for name in states[1]["gradients"]:
            with self.subTest(parameter=name):
                torch.testing.assert_close(states[1]["gradients"][name], states[2]["gradients"][name])
        torch.testing.assert_close(states[1]["loss_sums"], states[2]["loss_sums"])

    def test_invalid_batch_conditions_fail_before_loading(self):
        for n, batch, micro, threads, message in (
            (1, 10000, 4, 1, "sample count must be at least batch_size"),
            (1, 15, 4, 1, "batch_size must be a multiple of micro_batch_size"),
            (2, 12, 4, 1, "K must be a multiple of WORLD_SIZE"),
            (1, 0, 4, 1, "batch_size must be a positive integer"),
            (1, 16, 0, 1, "micro_batch_size must be a positive integer"),
            (1, 16, 4, 0, "replay-threads must be a positive integer"),
        ):
            with self.subTest(n=n, batch=batch, micro=micro, threads=threads):
                out = self.root / f"invalid-{n}-{batch}-{micro}-{threads}"
                args = train_arguments(self.initial / "checkpoint.pt", out)
                for flag, value in (("--batch-size", batch), ("--micro-batch-size", micro),
                                    ("--replay-threads", threads)):
                    args[args.index(flag) + 1] = str(value)
                # バッチの整除性の検査は、存在しない教師リストを読むより前である。
                if batch != 10000:
                    Path(args[args.index("--data-list") + 1]).unlink()
                if n == 2 or batch == 10000:
                    result = run_cli(args, n)
                else:
                    with isolated_cpu_fabric():
                        result = invoke_main(main, args)
                if n == 2:
                    # Each torchrun worker can emit its own diagnostic.
                    self.assertEqual(result.returncode, 1, result.stderr)
                    self.assertIn(f"minase_zero: microbatch count {message}", result.stderr)
                else:
                    assert_cli_error(self, result, message)
                self.assertFalse((out / "checkpoint.pt").exists())

    def test_train_outside_torchrun_and_missing_environment_variables_fail(self):
        args = train_arguments(self.initial / "checkpoint.pt", self.root / "outside")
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
