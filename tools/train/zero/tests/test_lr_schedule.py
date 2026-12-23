"""学習率の境界と、実際の更新・保存・再開で累計更新数が続くことを検証する。"""

import json
import unittest
from unittest.mock import patch

import torch

from minase_zero import train
from minase_zero.__main__ import main
from tests.cli import assert_cli_error, invoke_main, isolated_cpu_fabric, train_arguments
from tests.training import save_initial, single_thread, tiny_data, train_config, workspace


class LearningRateBoundaryTests(unittest.TestCase):
    def test_learning_rate_before_at_and_after_warmup(self):
        # η_base×min(1,(s+1)/250) from the learning-rate ADR, including both sides of saturation.
        for step in range(250):
            with self.subTest(optimizer_steps=step):
                actual = train.learning_rate(0.04, step, lr_schedule="constant", completed_steps=0, total_steps=1)
                self.assertEqual(actual, 0.04 * min(1.0, (step + 1) / 250))
                self.assertAlmostEqual(actual, (0.04 / 250) * (step + 1), places=15)
        for step, expected in ((0, 0.04 * min(1.0, 1 / 250)), (248, 0.04 * min(1.0, 249 / 250)),
                               (249, 0.04), (250, 0.04), (10_000, 0.04)):
            with self.subTest(optimizer_steps=step):
                self.assertEqual(
                    train.learning_rate(0.04, step, lr_schedule="constant", completed_steps=0, total_steps=1),
                    expected,
                )

    def test_resume_requires_an_explicit_base_learning_rate(self):
        arguments = ["train", "--resume", "/unused", "--device", "cpu", "--replay-threads", "1"]
        assert_cli_error(self, invoke_main(main, arguments), "--lr")


class LearningRateUpdateTests(unittest.TestCase):
    def setUp(self):
        self.root = workspace(self, "minase-lr-tests-")
        single_thread(self)

    def arguments(self, checkpoint, out):
        path = tiny_data(self.root / "two-training-positions.mnsd")
        return train_arguments(checkpoint, out, paths=[path], batch_size=1, micro_batch_size=1, checkpoint_steps=1)

    def test_each_optimizer_group_has_scheduled_lr_at_step(self):
        out = self.root / "two-updates"
        args = self.arguments(save_initial(self.root / "initial.pt"), out)
        sgd = torch.optim.SGD
        rates = []

        def optimizer(parameters, **kwargs):
            parameters = list(parameters)
            result = sgd([{"params": parameters[::2], "lr": 0.7},
                          {"params": parameters[1::2], "lr": 0.9}], **kwargs)
            result.register_step_pre_hook(lambda opt, _args, _kwargs: rates.append([group["lr"] for group in opt.param_groups]))
            return result

        with isolated_cpu_fabric(), patch.object(torch.optim, "SGD", side_effect=optimizer):
            train.train_new(*train_config(args))
        self.assertEqual(len(rates), 2)
        for groups, expected in zip(rates, (0.01 / 250, 0.02 / 250), strict=True):
            self.assertEqual(len(groups), 2)
            for rate in groups:
                self.assertAlmostEqual(rate, expected, places=15)
        summary = json.loads((out / "summary.json").read_text())
        self.assertEqual(summary["lr"], 0.01)
        self.assertAlmostEqual(summary["last_lr"], 0.02 / 250, places=15)

    def test_next_cycle_uses_saved_optimizer_step_at_warmup_boundary(self):
        checkpoint = save_initial(self.root / "cycle-one.pt", optimizer_steps=249, completed_steps=2, total_steps=2)
        out = self.root / "cycle-two"
        config, _ = train_config(self.arguments(checkpoint, out))
        with isolated_cpu_fabric():
            train.train_new({**config, "cycle": 2}, out)
        state = torch.load(out / "checkpoint.pt", weights_only=True)
        summary = json.loads((out / "summary.json").read_text())
        expected = [(1, 249, 250, 0.01), (2, 249, 251, 0.01)]
        for record in (state, summary):
            self.assertEqual((record["optimizer_steps_start"], record["optimizer_steps"]), (249, 251))
            self.assertEqual(record["config"]["lr"], 0.01)
            self.assertEqual([(point["completed_steps"], point["optimizer_steps_start"], point["optimizer_steps"], point["lr"])
                              for point in record["learning_curve"]], expected)
        self.assertEqual(state["optimizer"]["param_groups"][0]["lr"], 0.01)
        self.assertEqual(summary["last_lr"], 0.01)
