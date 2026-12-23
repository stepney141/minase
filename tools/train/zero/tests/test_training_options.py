"""学習率スケジュール、バッチの組、抽出倍率、および重み減衰の対象の分割を検証する。"""

from dataclasses import replace
import hashlib
import json
import math
import signal
import unittest

import numpy as np
import torch

from minase_zero import data as data_module
from minase_zero import runner as runner_module
from minase_zero import train
from minase_zero.__main__ import main
from minase_zero.encoding import encode_planes, policy_mask
from minase_zero.net import ZeroNet
from tests.cli import (
    assert_cli_error,
    interrupt_after_checkpoint,
    invoke_main,
    isolated_cpu_fabric,
    require_success,
    run_cli,
    train_arguments,
)
from tests.test_runner import RunnerCase
from tests.training import (
    initial_state,
    resume_arguments,
    save_initial,
    short_arguments,
    short_replay,
    single_thread,
    tiny_data,
    train_config,
    workspace,
)


DECAYED_PARAMETER_NAMES = frozenset({
    "trunk.0.weight",
    "trunk.3.conv1.weight",
    "trunk.3.conv2.weight",
    "policy_head.0.weight",
    "policy_head.3.weight",
    "value_head.0.weight",
    "value_head.4.weight",
    "value_head.6.weight",
})

NON_DECAYED_PARAMETER_NAMES = frozenset({
    "trunk.1.weight",
    "trunk.1.bias",
    "trunk.3.bn1.weight",
    "trunk.3.bn1.bias",
    "trunk.3.bn2.weight",
    "trunk.3.bn2.bias",
    "policy_head.1.weight",
    "policy_head.1.bias",
    "policy_head.3.bias",
    "value_head.1.weight",
    "value_head.1.bias",
    "value_head.4.bias",
    "value_head.6.bias",
})


def reference_multipass_schedule(total: int, count: int, seed: int) -> list[int]:
    """1つのPCG64乱数生成器から巡ごとに一様な順列を作って連結する独立参照実装。"""
    rng = np.random.Generator(np.random.PCG64(seed))
    schedule: list[int] = []
    remaining = count
    while remaining > 0:
        pass_len = min(remaining, total)
        permutation = list(range(total))
        for index in range(pass_len):
            other = int(rng.integers(index, total, dtype=np.int64))
            permutation[index], permutation[other] = permutation[other], permutation[index]
        schedule.extend(permutation[:pass_len])
        remaining -= pass_len
    return schedule


class ConstantBaselineEquivalenceTests(unittest.TestCase):
    def test_constant_single_pass_all_decay_matches_single_group_sgd_reference(self):
        """constant・倍率1・全パラメータ減衰のCPU学習が、1群SGDと単一巡抽出の参照計算と一致する。"""
        single_thread(self)
        root = workspace(self, "minase-train-equiv-")
        paths = short_replay(root)
        initial_path = save_initial(root / "initial.pt", seed=23)
        out = root / "trained"
        args = short_arguments(
            initial_path,
            out,
            paths,
            samples="latest",
            sample_multiplier=1,
            lr_schedule="constant",
            weight_decay_targets="all",
            micro_batch_size=2,
            checkpoint_steps=1,
        )
        config, out_dir = train_config(args)
        with isolated_cpu_fabric():
            train.train_new(config, out_dir)
        actual_state = torch.load(out / "checkpoint.pt", map_location="cpu", weights_only=True)
        actual_summary = json.loads((out / "summary.json").read_text(encoding="utf-8"))

        # Independent single-pass, single-group SGD reference calculation.
        initial = torch.load(initial_path, map_location="cpu", weights_only=True)
        dataset, _, _, retained = data_module.read_replay_buffer(
            paths,
            paths[-1:],
            42,
            samples="latest",
            sample_multiplier=1,
            rank=0,
            world_size=1,
            batch_size=4,
            micro_batch_size=2,
            replay_threads=1,
        )
        selected = data_module.sample_training_indices(16, 13, 42)
        self.assertEqual(
            actual_summary["sample_sha256"],
            hashlib.sha256(selected.astype("<i8").tobytes()).hexdigest(),
        )
        ref_net = ZeroNet(1, 2)
        ref_net.load_state_dict(initial["model"])
        ref_net.train()
        ref_opt = torch.optim.SGD(
            ref_net.parameters(), lr=0.01, momentum=0.9, weight_decay=0.0001, nesterov=True,
        )
        compiled = train.compile_training(ref_net)
        mask = torch.from_numpy(policy_mask())
        training_rows = np.flatnonzero(~dataset.validation)
        assigned = data_module.rank_microbatches(selected, 4, 2, 0, 1)
        order = training_rows[np.searchsorted(retained, assigned)]

        total_sums = {name: 0.0 for name in train.LOSS_NAMES}
        expected_curve = []
        for step in range(3):
            ref_opt.zero_grad(set_to_none=True)
            step_sums = torch.zeros(len(train.LOSS_NAMES), dtype=torch.float32)
            for micro in order[step]:
                with train.compiled_forward_context():
                    tensors = train._batch(compiled, dataset, micro, torch.device("cpu"), {"precision": "fp32"})
                losses = train.compute_training_losses(*tensors, 0.333, mask)
                (train.total_loss(losses) * 0.5).backward()
                with torch.no_grad():
                    step_sums.add_(torch.stack([loss.detach() for loss in losses]) * 2)
            torch.nn.utils.clip_grad_norm_(compiled.parameters(), 10.0, error_if_nonfinite=True)
            lr = 0.01 * min(1.0, (step + 1) / 250)
            for group in ref_opt.param_groups:
                group["lr"] = lr
            ref_opt.step()
            step_dict = {name: 0.0 for name in train.LOSS_NAMES}
            train._accumulate(total_sums, tuple(step_sums), 1)
            train._accumulate(step_dict, tuple(step_sums), 1)
            expected_curve.append((step + 1, lr, train._mean(step_dict, 4)))

        ref_state = ref_net.state_dict()
        self.assertEqual(actual_state["model"].keys(), ref_state.keys())
        for key in sorted(ref_state):
            self.assertTrue(torch.equal(actual_state["model"][key], ref_state[key]), key)
        self.assertEqual(actual_summary["training_losses"], train._mean(total_sums, 12))
        self.assertEqual(
            [(p["completed_steps"], p["lr"], p["training_losses"]) for p in actual_summary["learning_curve"]],
            expected_curve,
        )


class CliOptionValidationTests(unittest.TestCase):
    def setUp(self):
        self.root = workspace(self, "minase-train-cli-opts-")

    def test_train_requires_schedule_multiplier_and_decay_targets(self):
        base = train_arguments(self.root / "initial.pt", self.root / "out")
        for flag in ("--lr-schedule", "--sample-multiplier", "--weight-decay-targets"):
            with self.subTest(missing=flag):
                args = base.copy()
                index = args.index(flag)
                del args[index:index + 2]
                assert_cli_error(self, invoke_main(main, args), flag)
                self.assertFalse((self.root / "out").exists())

        for flag, invalid, reason in (
            ("--lr-schedule", "linear", "--lr-schedule"),
            ("--sample-multiplier", "0", "sample_multiplier"),
            ("--sample-multiplier", "-2", "sample_multiplier"),
            ("--sample-multiplier", "1.5", "--sample-multiplier"),
            ("--weight-decay-targets", "bias", "--weight-decay-targets"),
        ):
            with self.subTest(flag=flag, invalid=invalid):
                args = base.copy()
                args[args.index(flag) + 1] = invalid
                with isolated_cpu_fabric():
                    assert_cli_error(self, invoke_main(main, args), reason)
                self.assertFalse((self.root / "out").exists())

    def test_integer_samples_rejects_sample_multiplier_other_than_one(self):
        paths = short_replay(self.root)
        initial = save_initial(self.root / "initial.pt")
        out = self.root / "out"
        args = short_arguments(initial, out, paths, samples=8, sample_multiplier=2)
        with isolated_cpu_fabric():
            assert_cli_error(self, invoke_main(main, args), "sample_multiplier")
        self.assertFalse(out.exists())

    def test_resume_rejects_options_on_cli_and_requires_them_in_checkpoint_config(self):
        out = self.root / "resume-dir"
        base = resume_arguments(out)
        for extra in (
            ["--lr-schedule", "cosine"],
            ["--sample-multiplier", "2"],
            ["--weight-decay-targets", "weights"],
        ):
            with self.subTest(extra=extra):
                assert_cli_error(self, invoke_main(main, [*base, *extra]), f"unrecognized arguments: {extra[0]}")

        out.mkdir()
        complete_config = {
            "blocks": 1,
            "channels": 2,
            "samples": "latest",
            "sample_multiplier": 1,
            "lr_schedule": "constant",
            "weight_decay_targets": "all",
            "lr": 0.01,
        }
        for missing in ("sample_multiplier", "lr_schedule", "weight_decay_targets"):
            with self.subTest(missing_in_checkpoint=missing):
                partial_config = {k: v for k, v in complete_config.items() if k != missing}
                torch.save(
                    {**initial_state(optimizer_steps=1, completed_steps=1, total_steps=3), "config": partial_config},
                    out / "checkpoint.pt",
                )
                assert_cli_error(self, invoke_main(main, base), f"resume requires {missing} in checkpoint config")


class RunnerTrainingOptionsTests(RunnerCase):
    def test_options_rejects_invalid_batch_pairs_schedules_multipliers_and_decay_targets(self):
        for changes in (
            {"micro_batch_size": 0},
            {"micro_batch_size": -64},
            {"micro_batch_size": True},
            {"batch_size": 256, "micro_batch_size": 100},
            {"lr_schedule": "linear"},
            {"sample_multiplier": 0},
            {"sample_multiplier": -1},
            {"sample_multiplier": True},
            {"weight_decay_targets": "bn"},
        ):
            with self.subTest(changes=changes), self.assertRaises(ValueError):
                replace(self.options, **changes)

    def test_runner_rejects_gpu_indivisible_microbatches_before_generation_or_seed_allocation(self):
        (self.root / "seed-ledger.jsonl").touch()
        self.remote.hardware.update(gpu_count=4, cpus_available=16)
        bad_options = replace(
            self.options,
            machine="vast",
            vast_instance=99,
            session=None,
            cycle_cu=None,
            threads_per_gpu=4,
            batch_size=256,
            micro_batch_size=128,
        )
        bad_runner = runner_module.Runner(bad_options, self.remote)
        self.addCleanup(bad_runner.remote.trace.close)
        with self.assertRaisesRegex(ValueError, "microbatch"):
            bad_runner.run()
        self.assertEqual(self.remote.starts, [])
        self.assertEqual((self.root / "seed-ledger.jsonl").read_bytes(), b"")
        self.assertFalse((self.root / "cycles/cycle-0001/train-data.json").exists())

    def test_runner_forwards_options_records_logs_and_rejects_mismatched_saved_training_config(self):
        (self.root / "seed-ledger.jsonl").touch()
        self.remote.hardware.update(gpu_count=4, cpus_available=16)
        good_options = replace(
            self.options,
            machine="vast",
            vast_instance=99,
            session=None,
            cycle_cu=None,
            threads_per_gpu=4,
            batch_size=256,
            micro_batch_size=64,
            lr_schedule="cosine",
            sample_multiplier=4,
            weight_decay_targets="weights",
        )
        good_runner = runner_module.Runner(good_options, self.remote)
        self.addCleanup(good_runner.remote.trace.close)
        cmd = good_runner.training_command(1, ["a.mnsd"], ["a.mnsd"])
        self.assertEqual(cmd[cmd.index("--batch-size") + 1], "256")
        self.assertEqual(cmd[cmd.index("--micro-batch-size") + 1], "64")
        self.assertEqual(cmd[cmd.index("--lr-schedule") + 1], "cosine")
        self.assertEqual(cmd[cmd.index("--sample-multiplier") + 1], "4")
        self.assertEqual(cmd[cmd.index("--weight-decay-targets") + 1], "weights")
        (self.root / "cycles/cycle-0001/train-data.json").unlink()

        def complete(stem, body):
            if stem.endswith("/selfplay"):
                for name in ("chunk-00000.mnsd", "chunk-00000.json", "chunk-00001.mnsd", "chunk-00001.json"):
                    (self.remote_root / stem / name).parent.mkdir(parents=True, exist_ok=True)
                    (self.remote_root / stem / name).write_bytes(b"chunk")
                (self.remote_root / stem / "config.json").write_text(
                    json.dumps(
                        {
                            "generation_commit": good_options.generation_commit,
                            "network_sha256": hashlib.sha256(
                                (self.root / "cycles/cycle-0000/model.onnx").read_bytes()
                            ).hexdigest(),
                            "nn_backend": "tensorrt",
                            "seed": 1_000_000_000,
                            "games": 10,
                            "chunk_games": 5,
                            "simulations": 32,
                            "resign_threshold": 0.0,
                            "start_position": "initial",
                        }
                    )
                    + "\n"
                )
                (self.remote_root / stem / "summary.json").write_text(
                    json.dumps(
                        {
                            "games": 10,
                            "chunks": 2,
                            "target_positions": 1000,
                            "training_positions": 1000,
                            "training_files": ["chunk-00000.mnsd", "chunk-00001.mnsd"],
                            "resign_calibration_games": [],
                        }
                    )
                    + "\n"
                )
            elif stem.endswith("/train"):
                (self.remote_root / stem).mkdir(parents=True, exist_ok=True)
                net_bytes = b"trained-onnx"
                (self.remote_root / stem / "model.onnx").write_bytes(net_bytes)
                (self.remote_root / stem / "checkpoint.pt").write_bytes(b"trained-ckpt")
                (self.remote_root / stem / "summary.json").write_text(
                    json.dumps(
                        {
                            "cycle": 1,
                            "lr": 0.01,
                            "config": {
                                "batch_size": 256,
                                "micro_batch_size": 64,
                                "lr": 0.01,
                                "lr_schedule": "cosine",
                                "sample_multiplier": 4,
                                "weight_decay_targets": "weights",
                            },
                            "network_sha256": hashlib.sha256(net_bytes).hexdigest(),
                        }
                    )
                    + "\n"
                )
            elif stem.endswith("/check"):
                (self.remote_root / stem).mkdir(parents=True, exist_ok=True)
                (self.remote_root / stem / "elapsed-seconds").write_text("5\n")
                for batch in (1, 7, 256):
                    for backend in ("cpu", "trt"):
                        (self.remote_root / stem / f"{backend}-b{batch}.compare.exit").write_text("0\n")
                        (self.remote_root / stem / f"{backend}-b{batch}.compare.json").write_text('{"ok": true}\n')
            return 0

        self.remote.on_start = complete
        good_runner.run()
        cycle_row = json.loads((self.root / "cycles.jsonl").read_text())
        session_row = json.loads((self.root / "sessions.jsonl").read_text())
        for row in (cycle_row, session_row):
            self.assertEqual(row["batch_size"], 256)
            self.assertEqual(row["micro_batch_size"], 64)
            self.assertEqual(row["lr_schedule"], "cosine")
            self.assertEqual(row["sample_multiplier"], 4)
            self.assertEqual(row["weight_decay_targets"], "weights")

        # Re-invoking training() on a cycle whose saved summary["config"] disagrees with Options must fail fast.
        for mismatch in (
            {"batch_size": 512},
            {"micro_batch_size": 32},
            {"lr_schedule": "constant"},
            {"sample_multiplier": 1},
            {"weight_decay_targets": "all"},
        ):
            with self.subTest(mismatch=mismatch):
                mismatched_runner = runner_module.Runner(replace(good_options, **mismatch), self.remote)
                self.addCleanup(mismatched_runner.remote.trace.close)
                with self.assertRaisesRegex(ValueError, "does not match"):
                    mismatched_runner.training(1, ["a.mnsd"], ["a.mnsd"])

    def test_remote_summary_mismatch_is_rejected_before_committing_local_summary(self):
        (self.root / "seed-ledger.jsonl").touch()
        options = replace(self.options, lr_schedule="constant")
        runner = runner_module.Runner(options, self.remote)
        self.addCleanup(runner.remote.trace.close)

        def complete_mismatched(stem, body):
            if stem.endswith("/selfplay"):
                for name in ("chunk-00000.mnsd", "chunk-00000.json", "chunk-00001.mnsd", "chunk-00001.json"):
                    (self.remote_root / stem / name).parent.mkdir(parents=True, exist_ok=True)
                    (self.remote_root / stem / name).write_bytes(b"chunk")
                (self.remote_root / stem / "config.json").write_text(
                    json.dumps(
                        {
                            "generation_commit": options.generation_commit,
                            "network_sha256": hashlib.sha256(
                                (self.root / "cycles/cycle-0000/model.onnx").read_bytes()
                            ).hexdigest(),
                            "nn_backend": "tensorrt",
                            "seed": 1_000_000_000,
                            "games": 10,
                            "chunk_games": 5,
                            "simulations": 32,
                            "resign_threshold": 0.0,
                            "start_position": "initial",
                        }
                    )
                    + "\n"
                )
                (self.remote_root / stem / "summary.json").write_text(
                    json.dumps(
                        {
                            "games": 10,
                            "chunks": 2,
                            "target_positions": 1000,
                            "training_positions": 1000,
                            "training_files": ["chunk-00000.mnsd", "chunk-00001.mnsd"],
                            "resign_calibration_games": [],
                        }
                    )
                    + "\n"
                )
            elif stem.endswith("/train"):
                (self.remote_root / stem).mkdir(parents=True, exist_ok=True)
                net_bytes = b"trained-onnx"
                (self.remote_root / stem / "model.onnx").write_bytes(net_bytes)
                (self.remote_root / stem / "checkpoint.pt").write_bytes(b"trained-ckpt")
                (self.remote_root / stem / "summary.json").write_text(
                    json.dumps(
                        {
                            "cycle": 1,
                            "lr": 0.01,
                            "config": {
                                "batch_size": 256,
                                "micro_batch_size": 256,
                                "lr": 0.01,
                                "lr_schedule": "cosine",
                                "sample_multiplier": 1,
                                "weight_decay_targets": "all",
                            },
                            "network_sha256": hashlib.sha256(net_bytes).hexdigest(),
                        }
                    )
                    + "\n"
                )
            return 0

        self.remote.on_start = complete_mismatched
        with self.assertRaisesRegex(ValueError, "lr_schedule.*does not match"):
            runner.run()
        self.assertFalse((self.root / "cycles/cycle-0001/train/summary.json").exists())
        self.assertFalse((self.root / "cycles.jsonl").exists())
        self.assertFalse((self.root / "sessions.jsonl").exists())


class CosineScheduleTests(unittest.TestCase):
    def test_cosine_formula_at_start_quarter_midpoint_three_quarter_end_single_step_and_warmup(self):
        # Post-warmup (optimizer_steps >= 249): warmup factor = 1.0, U = 5 -> t in {0, 1, 2, 3, 4}.
        expected_u5 = [
            0.01 * (0.1 + 0.9 * (1.0 + math.cos(math.pi * t / 4)) / 2.0)
            for t in range(5)
        ]
        for t, expected in enumerate(expected_u5):
            with self.subTest(t=t):
                self.assertAlmostEqual(
                    train.learning_rate(0.01, 249 + t, lr_schedule="cosine", completed_steps=t, total_steps=5),
                    expected,
                    places=15,
                )
        self.assertAlmostEqual(expected_u5[0], 0.01, places=15)
        self.assertAlmostEqual(expected_u5[2], 0.0055, places=15)
        self.assertAlmostEqual(expected_u5[4], 0.001, places=15)

        # U == 1: cosine factor is 1.0.
        self.assertAlmostEqual(
            train.learning_rate(0.01, 249, lr_schedule="cosine", completed_steps=0, total_steps=1),
            0.01,
            places=15,
        )
        self.assertAlmostEqual(
            train.learning_rate(0.01, 0, lr_schedule="cosine", completed_steps=0, total_steps=1),
            0.01 / 250,
            places=15,
        )
        # Combined warmup (s=99 -> 100/250 = 0.4) and quarter-cycle cosine (U=5, t=1).
        self.assertAlmostEqual(
            train.learning_rate(0.01, 99, lr_schedule="cosine", completed_steps=1, total_steps=5),
            0.4 * expected_u5[1],
            places=15,
        )
        for bad_kwargs in (
            {"lr_schedule": "unknown", "completed_steps": 0, "total_steps": 2},
            {"lr_schedule": "cosine", "completed_steps": -1, "total_steps": 2},
            {"lr_schedule": "cosine", "completed_steps": 2, "total_steps": 2},
            {"lr_schedule": "cosine", "completed_steps": 0, "total_steps": 0},
        ):
            with self.subTest(bad_kwargs=bad_kwargs), self.assertRaises(ValueError):
                train.learning_rate(0.01, 250, **bad_kwargs)

    def test_cosine_resets_t_next_cycle_and_resume_matches_uninterrupted(self):
        single_thread(self)
        root = workspace(self, "minase-cosine-")
        paths = short_replay(root)
        initial = save_initial(root / "initial.pt", optimizer_steps=249, completed_steps=1, total_steps=1)
        continuous = root / "continuous"
        resumed = root / "resumed"
        # L=13, r=2 -> S=26; batch_size=4 -> total_steps U=6 (non-linear interior points t=1..4).
        args_cont = short_arguments(initial, continuous, paths, lr_schedule="cosine", sample_multiplier=2)
        args_res = short_arguments(initial, resumed, paths, lr_schedule="cosine", sample_multiplier=2)

        require_success(run_cli(args_cont, 1))
        self.assertEqual(interrupt_after_checkpoint(args_res, root / "ready", 1), -signal.SIGKILL)
        require_success(run_cli(resume_arguments(resumed), 1))

        summary_cont = json.loads((continuous / "summary.json").read_text(encoding="utf-8"))
        summary_res = json.loads((resumed / "summary.json").read_text(encoding="utf-8"))
        rates = [point["lr"] for point in summary_cont["learning_curve"]]
        self.assertEqual(len(rates), 6)
        expected_rates = [0.01 * (0.1 + 0.9 * (1.0 + math.cos(math.pi * t / 5)) / 2.0) for t in range(6)]
        for actual, expected in zip(rates, expected_rates, strict=True):
            self.assertAlmostEqual(actual, expected, places=15)
        self.assertEqual(summary_cont["learning_curve"], summary_res["learning_curve"])
        self.assertEqual((continuous / "model.onnx").read_bytes(), (resumed / "model.onnx").read_bytes())

        # Next cycle resets completed_steps t to 0 while continuing optimizer_steps s from 255.
        cycle2_out = root / "cycle2"
        cycle2_args = short_arguments(
            continuous / "checkpoint.pt", cycle2_out, paths, lr_schedule="cosine", sample_multiplier=2,
        )
        cycle2_config, _ = train_config(cycle2_args)
        cycle2_config["cycle"] = 2
        with isolated_cpu_fabric():
            train.train_new(cycle2_config, cycle2_out)
        cycle2_summary = json.loads((cycle2_out / "summary.json").read_text(encoding="utf-8"))
        self.assertEqual((cycle2_summary["optimizer_steps_start"], cycle2_summary["optimizer_steps"]), (255, 261))
        for point, expected in zip(cycle2_summary["learning_curve"], expected_rates, strict=True):
            self.assertAlmostEqual(point["lr"], expected, places=15)


class SampleMultiplierTests(unittest.TestCase):
    def test_multipass_schedule_matches_single_rng_reference_and_deduplicates_memory(self):
        # Single-pass schedule is bit-identical to sample_training_indices.
        np.testing.assert_array_equal(
            data_module.sample_training_schedule(16, 13, 42),
            data_module.sample_training_indices(16, 13, 42),
        )
        root = workspace(self, "minase-mult-")
        paths = short_replay(root)
        # short_replay has older=3 training positions, latest=13 training positions -> T=16, L=13.
        # With sample_multiplier=4 -> S = 52 = 3 * 16 + 4.
        dataset, infos, selected, retained = data_module.read_replay_buffer(
            paths,
            paths[-1:],
            42,
            samples="latest",
            sample_multiplier=4,
            rank=0,
            world_size=1,
            batch_size=4,
            micro_batch_size=2,
            replay_threads=1,
        )
        self.assertEqual([info.training_count for info in infos], [3, 13])
        self.assertEqual(selected.tolist(), reference_multipass_schedule(16, 52, 42))
        for start in (0, 16, 32):
            self.assertEqual(sorted(selected[start:start + 16].tolist()), list(range(16)))
        # Memory holds each training position at most once plus latest validation (2 positions).
        self.assertEqual(retained.tolist(), list(range(16)))
        self.assertEqual(np.count_nonzero(~dataset.validation), 16)
        self.assertEqual(np.count_nonzero(dataset.validation), 2)

    def test_multipass_training_and_sigkill_resume_match_uninterrupted(self):
        single_thread(self)
        root = workspace(self, "minase-mult-resume-")
        paths = short_replay(root)
        initial = save_initial(root / "initial.pt")
        continuous = root / "continuous"
        resumed = root / "resumed"
        # L=13, r=3 -> S=39 > T=16; batch_size=4 -> total_steps=9, positions_seen=36.
        args_cont = short_arguments(initial, continuous, paths, sample_multiplier=3, checkpoint_steps=3)
        args_res = short_arguments(initial, resumed, paths, sample_multiplier=3, checkpoint_steps=3)
        require_success(run_cli(args_cont, 1))
        self.assertEqual(interrupt_after_checkpoint(args_res, root / "ready", 1), -signal.SIGKILL)
        require_success(run_cli(resume_arguments(resumed), 1))

        summary_cont = json.loads((continuous / "summary.json").read_text(encoding="utf-8"))
        summary_res = json.loads((resumed / "summary.json").read_text(encoding="utf-8"))
        self.assertEqual(summary_cont["sample_multiplier"], 3)
        self.assertEqual(summary_cont["sample_count"], 39)
        self.assertEqual(summary_cont["completed_steps"], 9)
        self.assertEqual(summary_cont["positions_seen"], 36)
        self.assertEqual(summary_cont["training_count"], 16)
        self.assertEqual(summary_cont["data_order_sha256"], summary_res["data_order_sha256"])
        self.assertEqual(summary_cont["training_losses"], summary_res["training_losses"])
        self.assertEqual((continuous / "model.onnx").read_bytes(), (resumed / "model.onnx").read_bytes())


class WeightDecayTargetsTests(unittest.TestCase):
    def setUp(self):
        self.root = workspace(self, "minase-wd-")
        single_thread(self)

    def _expected_single_step(
        self,
        model_state: dict[str, torch.Tensor],
        prior_buffers_by_name: dict[str, torch.Tensor],
        data_path,
        *,
        optimizer_steps_before: int,
        lr: float,
        momentum: float,
        weight_decay: float,
        clip_grad_norm: float,
        decayed_names: frozenset[str],
    ) -> tuple[dict[str, torch.Tensor], dict[str, torch.Tensor]]:
        data, _, selected, _ = data_module.read_replay_buffer(
            [data_path],
            [data_path],
            42,
            samples="latest",
            sample_multiplier=1,
            rank=0,
            world_size=1,
            batch_size=2,
            micro_batch_size=2,
            replay_threads=1,
        )
        indices = np.flatnonzero(~data.validation)[selected]
        model = ZeroNet(1, 2).train()
        model.load_state_dict(model_state)
        self.assertEqual({name for name, _ in model.named_parameters()}, DECAYED_PARAMETER_NAMES | NON_DECAYED_PARAMETER_NAMES)
        self.assertTrue(DECAYED_PARAMETER_NAMES.isdisjoint(NON_DECAYED_PARAMETER_NAMES))

        inputs = encode_planes(*(torch.from_numpy(col[indices]) for col in (data.boards, data.sides, data.lions)))
        logits = model.forward_logits(inputs)
        targets = torch.zeros(2, 35_856)
        for row, index in enumerate(indices):
            for candidate in range(int(data.policy_offsets[index]), int(data.policy_offsets[index + 1])):
                targets[row, int(data.policy_labels[candidate])] = int(data.policy_probabilities[candidate]) / 65_535
        results = torch.tensor(data.results[indices])
        roots = torch.tensor(data.values[indices], dtype=torch.float32) / 65_535
        mask = torch.from_numpy(policy_mask())
        policy_loss = -(targets[:, mask] * logits.policy[:, mask].log_softmax(1)).sum(1).mean()
        result_loss = torch.nn.functional.binary_cross_entropy_with_logits(logits.value.flatten(), results)
        root_loss = torch.nn.functional.binary_cross_entropy_with_logits(logits.value.flatten(), roots)
        value_loss = 0.667 * result_loss + 0.333 * root_loss
        (policy_loss + value_loss).backward()
        norm = sum(parameter.grad.double().square().sum() for parameter in model.parameters()).sqrt().item()
        self.assertGreater(norm, clip_grad_norm)
        rate = lr * min(1.0, (optimizer_steps_before + 1) / 250)
        expected_params = {}
        expected_buffers = {}
        for name, parameter in model.named_parameters():
            wd = weight_decay if name in decayed_names else 0.0
            gradient = parameter.grad.double() * (clip_grad_norm / norm) + wd * parameter.detach().double()
            buffer = momentum * prior_buffers_by_name[name].double() + gradient
            expected_params[name] = parameter.detach().double() - rate * (gradient + momentum * buffer)
            expected_buffers[name] = buffer
        return expected_params, expected_buffers

    def test_bidirectional_momentum_transfer_and_conv_linear_weight_only_decay(self):
        # 1) 1-group parent checkpoint (without weight_decay_targets in config) -> 2-group "weights".
        initial = initial_state(optimizer_steps=37, completed_steps=3, total_steps=3)
        self.assertNotIn("weight_decay_targets", initial["config"])
        self.assertEqual(len(initial["optimizer"]["param_groups"]), 1)
        initial_path = self.root / "parent-1group.pt"
        torch.save(initial, initial_path)

        ref_model = ZeroNet(1, 2)
        prior_buffers = {
            name: torch.full_like(param, index / 1024)
            for index, (name, param) in enumerate(ref_model.named_parameters(), 1)
        }
        path = tiny_data(self.root / "tiny.mnsd")
        expected_params, expected_buffers = self._expected_single_step(
            initial["model"],
            prior_buffers,
            path,
            optimizer_steps_before=37,
            lr=0.03,
            momentum=0.8,
            weight_decay=0.0002,
            clip_grad_norm=0.1,
            decayed_names=DECAYED_PARAMETER_NAMES,
        )

        out_weights = self.root / "cycle-weights"
        args_weights = train_arguments(
            initial_path,
            out_weights,
            paths=[path],
            batch_size=2,
            micro_batch_size=2,
            weight_decay_targets="weights",
        )
        cfg_weights, _ = train_config(args_weights)
        cfg_weights.update(cycle=2, lr=0.03, momentum=0.8, weight_decay=0.0002, clip_grad_norm=0.1)
        with isolated_cpu_fabric():
            train.train_new(cfg_weights, out_weights)
        state_weights = torch.load(out_weights / "checkpoint.pt", weights_only=True)
        groups = state_weights["optimizer"]["param_groups"]
        self.assertEqual(len(groups), 2)
        self.assertEqual(groups[0]["weight_decay"], 0.0002)
        self.assertEqual(groups[1]["weight_decay"], 0.0)
        ordered_weight_names = [
            *(name for name, _ in ref_model.named_parameters() if name in DECAYED_PARAMETER_NAMES),
            *(name for name, _ in ref_model.named_parameters() if name in NON_DECAYED_PARAMETER_NAMES),
        ]
        saved_ids_2group = [*groups[0]["params"], *groups[1]["params"]]
        buffers_after_weights = {}
        for name, saved_id in zip(ordered_weight_names, saved_ids_2group, strict=True):
            torch.testing.assert_close(
                state_weights["model"][name].double(), expected_params[name], rtol=2e-6, atol=2e-7, msg=name,
            )
            actual_buf = state_weights["optimizer"]["state"][saved_id]["momentum_buffer"]
            torch.testing.assert_close(actual_buf.double(), expected_buffers[name], rtol=1e-5, atol=2e-6, msg=name)
            buffers_after_weights[name] = actual_buf

        # 2) Reverse 2-group "weights" checkpoint -> 1-group "all" must also remap every momentum buffer accurately.
        expected_params_all, expected_buffers_all = self._expected_single_step(
            state_weights["model"],
            buffers_after_weights,
            path,
            optimizer_steps_before=38,
            lr=0.02,
            momentum=0.75,
            weight_decay=0.0003,
            clip_grad_norm=0.1,
            decayed_names=DECAYED_PARAMETER_NAMES | NON_DECAYED_PARAMETER_NAMES,
        )
        out_all = self.root / "cycle-all"
        args_all = train_arguments(
            out_weights / "checkpoint.pt",
            out_all,
            paths=[path],
            batch_size=2,
            micro_batch_size=2,
            weight_decay_targets="all",
        )
        cfg_all, _ = train_config(args_all)
        cfg_all.update(cycle=3, lr=0.02, momentum=0.75, weight_decay=0.0003, clip_grad_norm=0.1)
        with isolated_cpu_fabric():
            train.train_new(cfg_all, out_all)
        state_all = torch.load(out_all / "checkpoint.pt", weights_only=True)
        groups_all = state_all["optimizer"]["param_groups"]
        self.assertEqual(len(groups_all), 1)
        self.assertEqual(groups_all[0]["weight_decay"], 0.0003)
        for (name, _), saved_id in zip(ref_model.named_parameters(), groups_all[0]["params"], strict=True):
            torch.testing.assert_close(
                state_all["model"][name].double(), expected_params_all[name], rtol=2e-6, atol=2e-7, msg=name,
            )
            actual_buf = state_all["optimizer"]["state"][saved_id]["momentum_buffer"]
            torch.testing.assert_close(actual_buf.double(), expected_buffers_all[name], rtol=1e-5, atol=2e-6, msg=name)

    def test_unclassified_module_parameter_fails_fast(self):
        class ExtraParamNet(torch.nn.Module):
            def __init__(self):
                super().__init__()
                self.extra = torch.nn.Parameter(torch.ones(2))

        with self.assertRaisesRegex(ValueError, "unclassified parameter"):
            train._weight_decay_groups(ExtraParamNet())

    def test_weights_target_preserves_zero_weight_decay_across_sigkill_resume(self):
        paths = short_replay(self.root)
        initial = save_initial(self.root / "initial.pt")
        continuous = self.root / "continuous"
        resumed = self.root / "resumed"
        args_cont = short_arguments(initial, continuous, paths, weight_decay_targets="weights")
        args_res = short_arguments(initial, resumed, paths, weight_decay_targets="weights")
        require_success(run_cli(args_cont, 1))
        self.assertEqual(interrupt_after_checkpoint(args_res, self.root / "ready", 1), -signal.SIGKILL)
        require_success(run_cli(resume_arguments(resumed), 1))

        ckpt_cont = torch.load(continuous / "checkpoint.pt", weights_only=True)
        ckpt_res = torch.load(resumed / "checkpoint.pt", weights_only=True)
        self.assertEqual([g["weight_decay"] for g in ckpt_res["optimizer"]["param_groups"]], [0.0001, 0.0])
        for key in sorted(ckpt_cont["model"]):
            self.assertTrue(torch.equal(ckpt_cont["model"][key], ckpt_res["model"][key]), key)
        self.assertEqual((continuous / "model.onnx").read_bytes(), (resumed / "model.onnx").read_bytes())


if __name__ == "__main__":
    unittest.main()
