"""Exact rank assignments and short updates at the training boundary."""

import json
import sys
import unittest
from unittest.mock import patch

import numpy as np
import torch

from minase_zero import train
from minase_zero.data import rank_microbatches
from tests.cli import isolated_cpu_fabric, require_success, run_command
from tests.training import (resume_arguments, save_initial, saved_cycle, short_arguments, short_replay,
                            single_thread, train_config, workspace)


class RankAssignmentTests(unittest.TestCase):
    def test_microbatch_membership_and_order_follow_rank_for_every_update(self):
        selected = np.array([41, 9, 80, 3, 22, 58, 13, 76, 90, 7, 34, 2, 66, 15, 29, 100, 8, 75, 1])
        expected = {
            1: [[[[41, 9], [80, 3], [22, 58], [13, 76]], [[90, 7], [34, 2], [66, 15], [29, 100]]]],
            2: [[[[41, 9], [22, 58]], [[90, 7], [66, 15]]],
                [[[80, 3], [13, 76]], [[34, 2], [29, 100]]]],
            4: [[[[41, 9]], [[90, 7]]], [[[80, 3]], [[34, 2]]],
                [[[22, 58]], [[66, 15]]], [[[13, 76]], [[29, 100]]]],
        }
        for ranks, assignments in expected.items():
            for rank, expected_assignment in enumerate(assignments):
                with self.subTest(ranks=ranks, rank=rank):
                    actual = rank_microbatches(selected, 8, 2, rank, ranks)
                    self.assertCountEqual(actual.ravel().tolist(), np.ravel(expected_assignment).tolist())
                    self.assertEqual(actual.tolist(), expected_assignment)


class TrainingAssignmentTests(unittest.TestCase):
    def test_updates_and_resume_feed_the_assigned_data_rows(self):
        root = workspace(self)
        paths = short_replay(root)
        initial = save_initial(root / "initial.pt")
        resumed = root / "resumed"
        saved_cycle(resumed, paths, completed_steps=1, world_size=2)
        # At seed 42 with B=4 and m=2, rank 0 retains latest validation games
        # 6 and 8, and game 32 for diagnostics only (rank 1 trains on it).
        # Input row, source file, and game number identify the actual gradient input.
        expected = (
            [([[0, 6]], [(0, 13), (1, 11)]), ([[4, 8]], [(1, 7), (1, 33)]), ([[2, 1]], [(1, 1), (1, 0)])],
            [([[3, 2]], [(1, 10), (1, 5)]), ([[0, 4]], [(1, 3), (1, 32)]), ([[1, 5]], [(1, 4), (1, 34)])],
        )
        for start, arguments in ((0, short_arguments(initial, root / "new", paths)), (1, resume_arguments(resumed))):
            with self.subTest(start=start):
                directory = root / f"rows-{start}"
                directory.mkdir()
                result = run_command([
                    sys.executable, "-m", "torch.distributed.run", "--standalone", "--nproc-per-node", "2",
                    "-m", "tests.update_worker", "rows", str(directory), *arguments,
                ])
                for rank, updates in enumerate(expected):
                    observed = [json.loads(line) for line in (directory / f"rows-{rank}.jsonl").read_text().splitlines()]
                    self.assertEqual([entry["step"] for entry in observed], list(range(start, 3)), result.stderr)
                    for entry, (rows, games) in zip(observed, updates[start:], strict=True):
                        self.assertEqual(entry["rows"], rows, entry)
                        actual = [(entry["files"][row], entry["games"][row]) for micro in entry["rows"] for row in micro]
                        self.assertEqual(actual, games, entry)
                require_success(result)

    def test_momentum_and_loss_averages_include_each_update_across_saves(self):
        root = workspace(self)
        single_thread(self)
        paths = short_replay(root)
        initial = save_initial(root / "initial.pt")
        out = root / "trained"
        config, _ = train_config(short_arguments(initial, out, paths, checkpoint_steps=2))
        config["lr"] = 25.0
        gradients = (2.0, 3.0, 5.0)
        loss_rows = ((8, 4, 2), (16, 12, 4), (28, 8, 6))
        checkpoint = out / "checkpoint.pt"
        saves = {}

        def supply_update(fabric, model, optimizer, data, batches, config, mask, step):
            if step > 0 and checkpoint.exists():
                saves[step] = torch.load(checkpoint, weights_only=True)
            optimizer.zero_grad(set_to_none=True)
            parameter = next(model.parameters())
            parameter.grad = torch.zeros_like(parameter)
            parameter.grad.flatten()[0] = gradients[step]
            return torch.tensor(loss_rows[step], dtype=torch.float32)

        first_parameter = "trunk.0.weight"
        weight = torch.load(initial, weights_only=True)["model"][first_parameter].flatten()[0].item()
        momentum = 0.0
        expected = {}
        for step, gradient in enumerate(gradients, 1):
            decayed = gradient + 0.0001 * weight
            momentum = 0.9 * momentum + decayed
            weight -= (step / 10) * (decayed + 0.9 * momentum)
            expected[step] = (weight, momentum)

        # Supply known gradients; inspect committed checkpoints, not arguments to the writer.
        with isolated_cpu_fabric(), patch.object(train, "accumulate_gradients", side_effect=supply_update):
            train.train_new(config, out)
        self.assertEqual(set(saves), {2})
        state = torch.load(checkpoint, weights_only=True)
        for step, record in ((2, saves[2]), (3, state)):
            with self.subTest(completed_steps=step):
                self.assertEqual(record["completed_steps"], step)
                optimizer = record["optimizer"]
                identifier = optimizer["param_groups"][0]["params"][0]
                self.assertIn(identifier, optimizer["state"])
                actual_weight = record["model"][first_parameter].flatten()[0].item()
                actual_momentum = optimizer["state"][identifier]["momentum_buffer"].flatten()[0].item()
                self.assertAlmostEqual(actual_weight, expected[step][0], places=6)
                self.assertAlmostEqual(actual_momentum, expected[step][1], places=6)
        summary = json.loads((out / "summary.json").read_text())
        self.assertEqual(state["loss_sums"], {"policy": 52.0, "value": 24.0, "value_result": 12.0})
        self.assertEqual([(point["completed_steps"], point["training_losses"]) for point in summary["learning_curve"]], [
            (2, {"policy": 3.0, "value": 2.0, "value_result": 0.75}),
            (3, {"policy": 7.0, "value": 2.0, "value_result": 1.5}),
        ])
        for name, value in (("policy", 52 / 12), ("value", 2.0), ("value_result", 1.0)):
            self.assertAlmostEqual(summary["training_losses"][name], value, places=6)
