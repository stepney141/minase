"""学習器の損失、記録、入出力と拒否を、それぞれ判断のある段で確かめる。"""

import hashlib
import json
import math
import os
from pathlib import Path
import platform
import struct
import tempfile
import unittest
from unittest.mock import patch

import numpy as np
import torch

from minase_zero import train
from minase_zero.data import FileInfo, Header, read_replay_buffer
from minase_zero.encoding import encode_planes, policy_mask
from minase_zero.net import TrainingLogits, ZeroNet
from minase_zero.train import LOSS_NAMES, PolicyTargets, compute_losses, compute_training_losses, total_loss
from minase_zero.__main__ import main

from tests.cli import (COMMIT, assert_cli_error, assert_single_cli_error, init_arguments,
                       invoke_main, isolated_cpu_fabric, run_cli, train_arguments)
from tests.training import (SHORT_ORDER, initial_state, order_digest, resume_arguments, save_initial,
                            saved_cycle, short_arguments, short_replay, single_thread, tiny_data, train_config,
                            workspace)


class LossTests(unittest.TestCase):
    def setUp(self) -> None:
        previous = torch.get_num_threads()
        torch.set_num_threads(1)
        self.addCleanup(torch.set_num_threads, previous)

    def test_losses_use_masked_labels_quantized_probabilities_and_mixed_results(self) -> None:
        # 1局面目は候補1つ、2局面目は候補3つとし、候補数で平均する誤りも検出する。
        logits = torch.zeros(2, 35_856)
        logits[0, 17] = 2.0
        logits[1, 23] = -3.0
        logits.requires_grad_()
        values = torch.tensor([[80.0], [-80.0]], requires_grad=True)
        losses = compute_losses(
            logits, values, torch.tensor([0, 1, 1, 1]), torch.tensor([2, 4, 23, 500]),
            torch.tensor([65_535, 10_000, 20_000, 35_535]),
            torch.tensor([1.0, 0.5]), torch.tensor([0, 65_535]), 0.333, torch.from_numpy(policy_mask()),
        )
        expected_policy = (
            math.log(16_107 + math.exp(2))
            + math.log(16_107 + math.exp(-3)) + 3 * 20_000 / 65_535
        ) / 2

        def bce(logit: float, target: float) -> float:
            return max(logit, 0) + math.log1p(math.exp(-abs(logit))) - logit * target

        expected_value = (
            0.667 * bce(80, 1) + 0.333 * bce(80, 0)
            + 0.667 * bce(-80, 0.5) + 0.333 * bce(-80, 1)
        ) / 2
        self.assertAlmostEqual(losses[0].item(), expected_policy, places=5)
        self.assertAlmostEqual(losses[1].item(), expected_value, places=5)
        self.assertAlmostEqual(losses[2].item(), (bce(80, 1) + bce(-80, 0.5)) / 2, places=6)
        self.assertFalse(losses[2].requires_grad)
        self.assertTrue(all(loss.dtype == torch.float32 for loss in losses))
        total_loss(losses).backward()
        self.assertAlmostEqual(values.grad[0, 0].item(), (1 - 0.667) / 2, places=6)
        self.assertAlmostEqual(values.grad[1, 0].item(), -(0.667 * 0.5 + 0.333) / 2, places=6)
        self.assertGreater(logits.grad[0, 17].item(), 0)

    def test_training_loss_is_the_unweighted_sum_of_policy_and_value(self) -> None:
        # 一様方策のCEはlog(16108)、logit=0のBCEは教師によらずlog(2)となる。
        policy = torch.zeros(1, 35_856, requires_grad=True)
        value = torch.zeros(1, 1, requires_grad=True)
        targets = PolicyTargets(torch.tensor([0]), torch.tensor([2]), torch.tensor([65_535]))
        losses = compute_training_losses(TrainingLogits(policy, value), targets,
                                         torch.tensor([1.0]), torch.tensor([0.0]), 0.25,
                                         torch.from_numpy(policy_mask()))
        self.assertEqual(LOSS_NAMES, ("policy", "value", "value_result"))
        self.assertEqual(len(losses), 3)
        self.assertFalse(losses[2].requires_grad)
        loss = total_loss(losses)
        self.assertAlmostEqual(loss.item(), math.log(16_108) + math.log(2), places=5)
        loss.backward()
        self.assertAlmostEqual(value.grad.item(), -0.25, places=7)
        self.assertAlmostEqual(policy.grad[0, 2].item(), 1 / 16_108 - 1, places=6)

    def test_policy_loss_and_gradients_match_cross_entropy_definition(self) -> None:
        # Model probabilities on labels 0, 1, 3, 4 are exactly proportional
        # to the following integer weights. Label 2 is outside the mask.
        weights = ((1, 2, 1, 4), (3, 1, 2, 2), (2, 4, 1, 1))
        logits = torch.tensor(
            [[math.log(a), math.log(b), 90.0, math.log(c), math.log(d)] for a, b, c, d in weights],
            requires_grad=True,
        )
        rows = torch.tensor([0, 1, 1, 1, 2, 2])
        labels = torch.tensor([0, 1, 3, 4, 0, 3])
        targets = torch.tensor([65_535, 0, 12_345, 53_190, 32_768, 32_767])
        actual = compute_losses(
            logits, torch.zeros(3, 1), rows, labels, targets, torch.tensor([1.0, 0.0, 0.5]),
            torch.tensor([0, 65_535, 32_768]), 0.333, torch.tensor([True, True, False, True, True]),
        )[0]
        expected = (math.log(8) + math.log(4)
                    + (32_768 * math.log(4) + 32_767 * math.log(8)) / 65_535) / 3
        self.assertAlmostEqual(actual.item(), expected, places=6)
        q, r = 32_768 / 65_535, 32_767 / 65_535
        expected_gradient = torch.tensor([
            [1 / 8 - 1, 2 / 8, 0, 1 / 8, 4 / 8],
            [3 / 8, 1 / 8, 0, 2 / 8 - 12_345 / 65_535, 2 / 8 - 53_190 / 65_535],
            [2 / 8 - q, 4 / 8, 0, 1 / 8 - r, 1 / 8],
        ]) / 3
        torch.testing.assert_close(torch.autograd.grad(actual, logits)[0], expected_gradient)

    def test_bfloat_logits_do_not_round_quantized_teachers_before_mixing(self) -> None:
        policy, value, result = compute_losses(
            torch.zeros(1, 35_856, dtype=torch.bfloat16),
            torch.tensor([[20.0]], dtype=torch.bfloat16),
            torch.tensor([0]), torch.tensor([7]), torch.tensor([65_535]),
            torch.tensor([0.0]), torch.tensor([32_769]), 1.0, torch.from_numpy(policy_mask()),
        )
        expected = 20 + math.log1p(math.exp(-20)) - 20 * 32_769 / 65_535
        self.assertAlmostEqual(value.item(), expected, places=5)
        self.assertAlmostEqual(result.item(), 20, places=6)
        self.assertAlmostEqual(policy.item(), math.log(16_108), places=5)

    def test_masked_targets_raise_including_out_of_range_labels(self) -> None:
        for label in (143, -1, 35_856):
            with self.subTest(label=label), self.assertRaises(ValueError):
                compute_losses(
                    torch.zeros(1, 35_856), torch.zeros(1, 1),
                    torch.tensor([0]), torch.tensor([label]), torch.tensor([65_535]),
                    torch.tensor([1.0]), torch.tensor([0]), 0.333, torch.from_numpy(policy_mask()),
                )

    def test_masked_logits_have_no_effect_or_gradient_and_match_reference(self) -> None:
        mask = torch.from_numpy(policy_mask())
        logits = torch.full((2, 35_856), -1000.0)
        logits[0, [2, 4, 23]] = torch.tensor([math.log(2), math.log(3), math.log(5)])
        logits[1, [2, 4, 23]] = torch.tensor([math.log(7), math.log(11), math.log(13)])
        targets = (torch.tensor([0, 1, 1]), torch.tensor([2, 4, 23]),
                   torch.tensor([65_535, 21_845, 43_690]), torch.tensor([1.0, 0.0]), torch.tensor([0, 65_535]))
        expected = (math.log(10 / 2) + math.log(31 / 11) / 3 + math.log(31 / 13) * 2 / 3) / 2
        reference = compute_losses(logits, torch.zeros(2, 1), *targets, 0.333, mask)[0]
        self.assertAlmostEqual(reference.item(), expected, places=6)
        logits[:, ~mask] = 1_000_000
        logits.requires_grad_()
        changed = compute_losses(logits, torch.zeros(2, 1), *targets, 0.333, mask)[0]
        self.assertTrue(torch.equal(reference, changed))
        changed.backward()
        self.assertTrue(torch.all(logits.grad[:, ~mask] == 0))
        self.assertTrue(torch.any(logits.grad[:, mask] != 0))


class TrainValidationTests(unittest.TestCase):
    def setUp(self):
        self.root = workspace(self)

    def assert_rejected(self, arguments, reason):
        with isolated_cpu_fabric():
            assert_cli_error(self, invoke_main(main, arguments), reason)

    def test_invalid_commit_is_rejected_before_output(self):
        out = self.root / "initial"
        args = init_arguments(out, 0)
        args[-1] = "z" * 40
        assert_cli_error(self, invoke_main(main, args), "trainer-commit must be 40 hexadecimal digits")
        self.assertFalse(out.exists())

    def test_training_cli_reports_one_error_line_and_exits_one(self):
        assert_single_cli_error(self, run_cli(["init"]), "--blocks")
        assert_single_cli_error(self, invoke_main(main, []), "command")
        assert_single_cli_error(self, invoke_main(main, [*resume_arguments(self.root / "unused"), "--seed", "1"]),
                                "unrecognized arguments: --seed")

    def test_missing_checkpoint_does_not_create_output(self):
        out = self.root / "train"
        checkpoint = self.root / "missing.pt"
        self.assert_rejected(train_arguments(checkpoint, out), str(checkpoint))
        self.assertFalse(out.exists())

    def test_cpu_bf16_is_rejected(self):
        out = self.root / "train"
        args = train_arguments(self.root / "unused.pt", out)
        args[args.index("--precision") + 1] = "bf16"
        ranks = {name: str(value) for name, value in
                 zip(("WORLD_SIZE", "LOCAL_WORLD_SIZE", "RANK", "LOCAL_RANK"), (1, 1, 0, 0), strict=True)}
        with patch.dict(os.environ, ranks), patch("torch.cuda.is_bf16_supported", return_value=False):
            assert_cli_error(self, invoke_main(main, args), "precision bf16 requires device cuda")
        self.assertFalse(out.exists())

    def test_summary_marks_a_finished_run(self):
        summary = self.root / "summary.json"
        summary.write_bytes(b'{"completed_steps": 3}\n')
        model = self.root / "model.onnx"
        model.write_bytes(b"existing model")
        assert_cli_error(self, invoke_main(main, resume_arguments(self.root)), "training is already complete")
        self.assertEqual(summary.read_bytes(), b'{"completed_steps": 3}\n')
        self.assertEqual(model.read_bytes(), b"existing model")

    def test_unfinished_training_cannot_initialize_the_next_cycle(self):
        initial = save_initial(self.root / "partial.pt", optimizer_steps=1, completed_steps=1, total_steps=3)
        out = self.root / "next-cycle"
        self.assert_rejected(train_arguments(initial, out), "init checkpoint has unfinished updates")
        self.assertFalse(out.exists())

    def test_nonempty_training_output_is_preserved(self):
        out = self.root / "existing"
        out.mkdir()
        existing = out / "checkpoint.pt"
        existing.write_bytes(b"existing checkpoint")
        initial = save_initial(self.root / "initial.pt")
        self.assert_rejected(train_arguments(initial, out), "output directory must be empty")
        self.assertEqual({p.name: p.read_bytes() for p in out.iterdir()}, {"checkpoint.pt": b"existing checkpoint"})

    def test_empty_training_diagnostic_sample_is_rejected_before_updates(self):
        latest = tiny_data(self.root / "latest.mnsd", (0, 1))
        older = tiny_data(self.root / "older.mnsd", (7,))
        initial = save_initial(self.root / "initial.pt")
        for name, paths, reason in (
            ("none", [latest], "training diagnostic sample"),
            ("only-older", [older, latest], "latest training diagnostic sample"),
        ):
            with self.subTest(case=name):
                out = self.root / name
                args = train_arguments(initial, out, paths=paths, latest=[latest], samples=len(paths),
                                       batch_size=1, micro_batch_size=1)
                with isolated_cpu_fabric(), self.assertRaisesRegex(ValueError, rf"^{reason}\b"):
                    train.train_new(*train_config(args))
                self.assertEqual(list(out.iterdir()), [])


class TrainingRecordsTests(unittest.TestCase):
    def short_data(self, *, extra_validation: bool = False):
        paths = short_replay(workspace(self), extra_validation=extra_validation)
        config = {"data": list(map(str, paths)), "latest_data": [str(paths[-1])], "samples": "latest",
                  "sample_multiplier": 1, "batch_size": 4}
        data, infos, selected, _ = read_replay_buffer(
            paths, paths[-1:], 42, samples="latest", sample_multiplier=1, rank=0, world_size=1,
            batch_size=4, micro_batch_size=2, replay_threads=1,
        )
        return config, data, infos, selected

    def test_sampling_digest_preserves_seed_and_selection_order(self):
        config, _, infos, selected = self.short_data()
        order = SHORT_ORDER[:13]
        self.assertEqual(selected.tolist(), list(order))
        self.assertEqual(train._sampling_metadata(config, infos, selected), {
            "latest_data": config["latest_data"], "samples": "latest", "sample_multiplier": 1, "sample_count": 13,
            "replay_buffer_training_count": 16, "file_training_counts": [3, 13],
            "sample_sha256": hashlib.sha256(struct.pack("<13q", *order)).hexdigest(),
        })

    def test_counts_exclude_the_tail_and_old_validation(self):
        config, data, infos, selected = self.short_data()
        self.assertEqual(train._counts(data, infos, selected, config, 0), (12, 2))

    def test_data_order_digest_preserves_each_global_batch_in_order(self):
        first = train._update_order_digest(bytes(32).hex(), np.array([23, 0], dtype=np.int64))
        second = train._update_order_digest(first, np.array([17, 8], dtype=np.int64))
        self.assertEqual(first, order_digest([23, 0], 2))
        self.assertEqual(second, order_digest([23, 0, 17, 8], 2))

    def test_final_diagnostic_sets_use_the_selected_game_occurrences(self):
        config, data, _, _ = self.short_data(extra_validation=True)
        files = [{"header": {"seed": 11}}, {"header": {"seed": 22}}]
        diagnostics = {name: (data.games[indices].tolist(), description)
                       for name, indices, description in train._diagnostic_sets(data, config, files)}
        self.assertEqual(diagnostics, {
            "training_sample": ([13, 32], {"game_count": 2, "position_count": 2, "hash_modulus": 20,
                                          "hash_remainder": 1, "games": [{"seed": 11, "game": 13},
                                                                         {"seed": 22, "game": 32}]}),
            "latest_training_sample": ([32], {"game_count": 1, "position_count": 1, "hash_modulus": 20,
                                              "hash_remainder": 1, "games": [{"seed": 22, "game": 32}]}),
            "validation": ([6, 6, 8], {"game_count": 2, "position_count": 3, "hash_modulus": 20,
                                    "hash_remainder": 0, "games": [{"seed": 22, "game": 6}, {"seed": 22, "game": 8}]}),
        })

    def test_file_provenance_preserves_argument_path_and_source_metadata(self):
        _, _, infos, _ = self.short_data()
        info = infos[1]
        original = f"{info.path.parent}/./{info.path.name}"
        contents = info.path.read_bytes()
        record = train._file_provenance(original, info)
        self.assertEqual(record["path"], original)
        self.assertEqual(record["size"], len(contents))
        self.assertEqual(record["sha256"], hashlib.sha256(contents).hexdigest())
        self.assertEqual(record["position_count"], 15)
        self.assertEqual((record["training_count"], record["validation_count"]), (13, 2))
        header = record["header"]
        self.assertEqual((header["seed"], header["generation_commit"], header["network_checksum"]),
                         (22, "a" * 40, bytes(range(32)).hex()))

    def test_cpu_environment_records_the_actual_versions_and_machine(self):
        self.assertEqual(train._environment(COMMIT, torch.device("cpu")), {
            "trainer_commit": COMMIT, "python_version": platform.python_version(),
            "pytorch_version": str(torch.__version__), "numpy_version": str(np.__version__),
            "cuda_version": torch.version.cuda, "device_name": platform.machine(),
        })


class ResumeTests(unittest.TestCase):
    def setUp(self):
        self.root = workspace(self)

    def test_resume_compares_original_path_strings(self):
        paths = [str(self.root / "prior.mnsd"), str(self.root / "latest.mnsd")]
        records = [{"path": paths[0]}, {"path": f"{self.root}/./latest.mnsd"}]
        with self.assertRaisesRegex(ValueError, "path sequence differs from provenance"):
            train._validate_resume_paths({"data": paths}, records)

    def test_resume_checks_each_file_size_and_position_counts(self):
        header = Header(0, 1, "lishogi", True, "a" * 40, bytes(32), 128, 22, 15, 15)
        infos = [FileInfo(self.root / "prior.mnsd", 810, header, 4, 3, 1, (1, 2, 3, 4)),
                 FileInfo(self.root / "latest.mnsd", 2915, header, 15, 13, 2, tuple(range(15)))]
        known = [
            {"path": str(self.root / "prior.mnsd"), "size": 810, "training_count": 3, "validation_count": 1},
            {"path": str(self.root / "latest.mnsd"), "size": 2915, "training_count": 13, "validation_count": 2},
        ]
        for field in ("size", "training_count", "validation_count"):
            with self.subTest(field=field), self.assertRaisesRegex(ValueError, "size or position counts differ"):
                train._validate_resume_file_info([known[0], {**known[1], field: -1}], infos)

    def test_resume_checks_both_saved_sampling_records(self):
        correct = {"latest_data": ["latest.mnsd"], "samples": "latest", "sample_multiplier": 1, "sample_count": 13,
                   "replay_buffer_training_count": 16, "file_training_counts": [3, 13], "sample_sha256": "a" * 64}
        changes = {"latest_data": ["other.mnsd"], "samples": 13, "sample_multiplier": 2, "sample_count": 12,
                   "replay_buffer_training_count": 13, "file_training_counts": [13, 3], "sample_sha256": "b" * 64}
        for field, value in changes.items():
            changed = {**correct, field: value}
            for state, config in ((changed, correct), (correct, changed)):
                with self.subTest(field=field, state_changed=state is changed), self.assertRaisesRegex(
                    ValueError, f"sampling condition differs: {field}",
                ):
                    train._validate_resume_sampling(state, config, correct)

    def test_resume_recomputes_and_rejects_changed_sampling_without_rewriting_checkpoint(self):
        paths = short_replay(self.root)
        out = self.root / "partial"
        state = saved_cycle(out, paths, completed_steps=1)
        state["config"]["seed"] = 43
        self.assert_resume_rejected(out, state, "sampling condition differs: sample_sha256")

    def test_resume_rejects_mismatched_file_metadata_without_writing(self):
        paths = short_replay(self.root)
        for field, reason in (("path", "path sequence differs from provenance"),
                              ("size", "size or position counts differ")):
            with self.subTest(field=field):
                out = self.root / f"mismatched-{field}"
                state = saved_cycle(out, paths, completed_steps=1)
                second = state["provenance"]["files"][1]
                if field == "path":
                    second["path"] = f"{paths[1].parent}/./{paths[1].name}"
                else:
                    second["size"] += 1
                self.assert_resume_rejected(out, state, reason)

    def test_resume_reports_missing_provenance_path_before_missing_config_data(self):
        out = self.root / "malformed"
        out.mkdir()
        config, _ = train_config(train_arguments(self.root / "unused.pt", out))
        del config["data_list"], config["replay_threads"]
        state = initial_state(optimizer_steps=1, completed_steps=1, total_steps=3)
        state["config"].update(config)
        state["provenance"] = {"files": [{}]}
        self.assert_resume_rejected(out, state, "'path'")

    def assert_resume_rejected(self, out, state, reason):
        checkpoint = out / "checkpoint.pt"
        torch.save(state, checkpoint)
        before = checkpoint.read_bytes()
        with isolated_cpu_fabric():
            result = invoke_main(main, resume_arguments(out))
        assert_cli_error(self, result, reason)
        self.assertEqual(checkpoint.read_bytes(), before)
        self.assertFalse((out / "summary.json").exists())

    def test_resume_rejects_indivisible_saved_batch_before_reading_data(self):
        path = tiny_data(self.root / "tiny.mnsd")
        out = self.root / "partial"
        state = saved_cycle(out, (path,), completed_steps=1)
        state["config"].update(batch_size=3, micro_batch_size=2)
        path.unlink()
        self.assert_resume_rejected(out, state, "batch_size must be a multiple of micro_batch_size")

    def test_resume_rejects_changed_base_learning_rate_before_loading(self):
        torch.save({**initial_state(optimizer_steps=1, completed_steps=1, total_steps=3),
                    "config": {"blocks": 1, "channels": 2, "samples": "latest", "sample_multiplier": 1,
                               "lr_schedule": "constant", "weight_decay_targets": "all", "lr": 0.01}},
                   self.root / "checkpoint.pt")
        before = (self.root / "checkpoint.pt").read_bytes()
        result = invoke_main(main, resume_arguments(self.root, lr=0.02))
        assert_cli_error(self, result, "resume lr 0.02 differs from checkpoint lr 0.01")
        self.assertEqual((self.root / "checkpoint.pt").read_bytes(), before)
        self.assertFalse((self.root / "summary.json").exists())

    def test_legacy_checkpoint_without_samples_cannot_resume(self):
        data = tiny_data(self.root / "tiny.mnsd")
        out = self.root / "legacy"
        state = saved_cycle(out, (data,), completed_steps=1)
        del state["config"]["samples"]
        self.assert_resume_rejected(out, state, "resume requires samples in checkpoint config")

    def resume_finished(self, out):
        with isolated_cpu_fabric():
            train.resume(out, "cpu", 1, 0.01)
        return json.loads((out / "summary.json").read_text())

    def test_resume_reads_saved_paths_without_the_original_data_list(self):
        single_thread(self)
        out = self.root / "finished"
        paths = short_replay(self.root)
        saved_cycle(out, paths, completed_steps=3)
        out.with_name(out.name + "-data.json").unlink()
        summary = self.resume_finished(out)
        self.assertNotIn("data_list", summary["config"])
        self.assertEqual(summary["config"]["data"], list(map(str, paths)))
        self.assertEqual([record["path"] for record in summary["provenance"]["files"]], list(map(str, paths)))

    def test_resume_reads_a_single_replay_file_from_the_checkpoint(self):
        single_thread(self)
        out = self.root / "finished"
        path = tiny_data(self.root / "only-cycle.mnsd")
        saved_cycle(out, (path,), completed_steps=2)
        summary = self.resume_finished(out)
        self.assertEqual(summary["config"]["data"], [str(path)])
        self.assertEqual(summary["file_training_counts"], [2])
        self.assertEqual((summary["sample_count"], summary["validation_count"], summary["completed_steps"]), (2, 1, 2))
        self.assertEqual(summary["data_order_sha256"], order_digest([0, 1], 1))

    def test_resume_keeps_the_recorded_content_hash(self):
        single_thread(self)
        out = self.root / "finished"
        paths = short_replay(self.root)
        state = saved_cycle(out, paths, completed_steps=3)
        path = paths[0]
        contents = path.read_bytes()
        path.write_bytes(contents[:40] + b"f" * 40 + contents[80:])
        file_digest = hashlib.file_digest
        teachers = {path.resolve() for path in paths}

        def without_teacher_digest(source, *args, **kwargs):
            self.assertNotIn(Path(source.name).resolve(), teachers, "resume must not hash a teacher file again")
            return file_digest(source, *args, **kwargs)

        with patch.object(hashlib, "file_digest", side_effect=without_teacher_digest):
            summary = self.resume_finished(out)
        self.assertEqual(summary["provenance"]["files"][0]["sha256"],
                         state["provenance"]["files"][0]["sha256"])
        self.assertNotEqual(summary["provenance"]["files"][0]["sha256"], hashlib.sha256(path.read_bytes()).hexdigest())

    def test_final_checkpoint_recreates_outputs_without_updates(self):
        single_thread(self)
        out = self.root / "finished"
        state = saved_cycle(out, short_replay(self.root), completed_steps=3)
        checkpoint = out / "checkpoint.pt"
        before = checkpoint.read_bytes()
        expected = self.root / "expected.onnx"
        train.export_checkpoint(checkpoint, expected)
        summary = self.resume_finished(out)
        self.assertEqual(checkpoint.read_bytes(), before)
        self.assertEqual((out / "model.onnx").read_bytes(), expected.read_bytes())
        for key in ("completed_steps", "optimizer_steps", "learning_curve", "data_order_sha256"):
            self.assertEqual(summary[key], state[key], key)
        # Twelve positions with cumulative losses 24, 12, and 6 in the saved state.
        self.assertEqual(summary["training_losses"], {"policy": 2.0, "value": 1.0, "value_result": 0.5})


class TrainingCycleTests(unittest.TestCase):
    def setUp(self):
        self.root = workspace(self)
        single_thread(self)

    def run_training(self, arguments):
        with isolated_cpu_fabric():
            train.train_new(*train_config(arguments))

    def test_numeric_sample_count_reaches_checkpoint_and_limits_positions_seen(self):
        initial = save_initial(self.root / "initial.pt")
        data = tiny_data(self.root / "tiny.mnsd")
        out = self.root / "sample-one"
        self.run_training(train_arguments(initial, out, paths=[data], samples=1, batch_size=1, micro_batch_size=1))
        state = torch.load(out / "checkpoint.pt", weights_only=True)
        summary = json.loads((out / "summary.json").read_text())
        for record in (state, summary):
            self.assertEqual((record["config"]["samples"], record["positions_seen"]), (1, 1))
            self.assertIs(type(record["config"]["samples"]), int)

    def test_legacy_finished_checkpoint_can_initialize_the_next_cycle(self):
        initial = save_initial(self.root / "legacy.pt", optimizer_steps=12, completed_steps=3, total_steps=3)
        data = tiny_data(self.root / "tiny.mnsd")
        out = self.root / "next-cycle"
        self.run_training(train_arguments(initial, out, paths=[data], samples=2, batch_size=2, micro_batch_size=2))
        summary = json.loads((out / "summary.json").read_text())
        self.assertEqual((summary["samples"], summary["sample_count"], summary["optimizer_steps_start"]), (2, 2, 12))

    def test_summary_contains_three_final_diagnostics_and_loading_rss(self):
        paths = short_replay(self.root, extra_validation=True)
        out = self.root / "short"
        self.run_training(short_arguments(save_initial(self.root / "initial.pt"), out, paths))
        summary = json.loads((out / "summary.json").read_text())
        self.assertGreater(summary["loading_peak_rss_bytes"], 0)
        state = torch.load(out / "checkpoint.pt", weights_only=True)
        with torch.random.fork_rng(devices=[]):
            network = ZeroNet(1, 2)
        network.load_state_dict(state["model"])
        data, _, _, _ = read_replay_buffer(
            paths, paths[-1:], 42, samples="latest", sample_multiplier=1, rank=0,
            world_size=1, batch_size=4, micro_batch_size=2, replay_threads=1,
        )
        files_by_seed = {11: 0, 22: 1}
        expected = {
            "training_sample": (1, [(11, 13), (22, 32)], 2),
            "latest_training_sample": (1, [(22, 32)], 1),
            "validation": (0, [(22, 6), (22, 8)], 3),
        }
        self.assertEqual(summary["diagnostics"].keys(), expected.keys())
        mask = torch.from_numpy(policy_mask())
        for name, (remainder, games, positions) in expected.items():
            with self.subTest(diagnostic=name):
                diagnostic = summary["diagnostics"][name]
                self.assertEqual(diagnostic["games"], [{"seed": seed, "game": game} for seed, game in games])
                self.assertEqual((diagnostic["position_count"], diagnostic["game_count"]), (positions, len(games)))
                self.assertEqual((diagnostic["hash_modulus"], diagnostic["hash_remainder"]), (20, remainder))
                members = {(files_by_seed[seed], game) for seed, game in games}
                rows = np.array([i for i, key in enumerate(zip(data.file_indices, data.games, strict=True))
                                 if key in members], dtype=np.int64)
                self.assertEqual(len(rows), positions)
                metrics = train.diagnose(network, data, rows, torch.device("cpu"),
                                         {"batch_size": 2, "value_lambda": 0.333, "precision": "fp32"}, mask)
                torch.testing.assert_close({key: diagnostic[key] for key in metrics}, metrics, rtol=1e-6, atol=1e-8)
                self.assertGreater(diagnostic["legal_probability_mass"], 0)
                self.assertLessEqual(diagnostic["legal_probability_mass"], 1)
                self.assertLessEqual(diagnostic["log_legal_probability_mass"], 0)
                self.assertGreaterEqual(diagnostic["policy_agreement"], 0)
                self.assertLessEqual(diagnostic["policy_agreement"], 1)

    def test_init_carries_momentum_and_optimizer_steps_with_new_settings(self):
        initial = initial_state(optimizer_steps=37, completed_steps=3, total_steps=3)
        initial_path = self.root / "prior.pt"
        torch.save(initial, initial_path)
        path = tiny_data(self.root / "tiny.mnsd")
        data, _, selected, _ = read_replay_buffer([path], [path], 42, samples="latest", sample_multiplier=1,
                                                   rank=0, world_size=1,
                                                   batch_size=2, micro_batch_size=2, replay_threads=1)
        indices = np.flatnonzero(~data.validation)[selected]
        model = ZeroNet(1, 2).train()
        model.load_state_dict(initial["model"])
        inputs = encode_planes(*(torch.from_numpy(column[indices]) for column in (data.boards, data.sides, data.lions)))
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
        self.assertGreater(norm, 0.1)
        rate = 0.03 * 38 / 250
        expected = {}
        for index, (name, parameter) in enumerate(model.named_parameters(), 1):
            gradient = parameter.grad.double() * (0.1 / norm) + 0.0002 * parameter.detach().double()
            # The fixture gives even equal-shaped parameters distinct, exactly representable buffers.
            buffer = 0.8 * (index / 1024) + gradient
            expected[name] = (parameter.detach().double() - rate * (gradient + 0.8 * buffer), buffer)

        out = self.root / "next-cycle"
        arguments = train_arguments(initial_path, out, paths=[path], batch_size=2, micro_batch_size=2)
        config, _ = train_config(arguments)
        config.update(cycle=2, lr=0.03, momentum=0.8, weight_decay=0.0002, clip_grad_norm=0.1)
        with isolated_cpu_fabric():
            train.train_new(config, out)
        state = torch.load(out / "checkpoint.pt", weights_only=True)
        summary = json.loads((out / "summary.json").read_text())
        self.assertEqual((state["cycle"], state["completed_steps"], state["positions_seen"]), (2, 1, 2))
        self.assertEqual((state["optimizer_steps_start"], state["optimizer_steps"]), (37, 38))
        group = state["optimizer"]["param_groups"][0]
        self.assertAlmostEqual(group["lr"], rate, places=15)
        self.assertEqual((group["momentum"], group["weight_decay"], group["nesterov"]), (0.8, 0.0002, True))
        for (name, (parameter, buffer)), identifier in zip(expected.items(), group["params"], strict=True):
            torch.testing.assert_close(state["model"][name].double(), parameter, rtol=2e-6, atol=2e-7)
            torch.testing.assert_close(state["optimizer"]["state"][identifier]["momentum_buffer"].double(), buffer,
                                       rtol=1e-5, atol=2e-6)
        for key, value in (("policy", policy_loss), ("value", value_loss), ("value_result", result_loss)):
            self.assertAlmostEqual(summary["training_losses"][key], value.item(), places=5)


class DataListTests(unittest.TestCase):
    def test_invalid_data_lists_report_filename_and_one_error_line(self):
        with tempfile.TemporaryDirectory(prefix="minase-data-list-") as directory:
            root = Path(directory)
            arguments = train_arguments(root / "unused.pt", root / "out")
            path = Path(arguments[arguments.index("--data-list") + 1])
            for content, reason in (
                (b"[]", "data list must be a nonempty JSON array"),
                (b"{}", "data list must be a nonempty JSON array"),
                (b"[", "cannot read data list"),
                (b'["valid.mnsd", 7]', "data list must be a nonempty JSON array"),
                (b'[""]', "data list must be a nonempty JSON array"),
                (b"\xff", "cannot read data list"),
            ):
                with self.subTest(content=content):
                    path.write_bytes(content)
                    with isolated_cpu_fabric():
                        result = invoke_main(main, arguments)
                    assert_single_cli_error(self, result, f"{path}: {reason}")
                    self.assertFalse((root / "out").exists())
            path.unlink()
            with isolated_cpu_fabric():
                assert_single_cli_error(self, invoke_main(main, arguments), f"{path}: cannot read data list")
            self.assertFalse((root / "out").exists())


if __name__ == "__main__":
    unittest.main()
