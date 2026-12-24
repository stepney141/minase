"""学習率の境界と、実際の更新・保存・再開で累計更新数が続くことを検証する。"""

import json
import unittest

import torch
from torch.optim.optimizer import register_optimizer_step_pre_hook

from minase_zero import train
from minase_zero.__main__ import main
from tests.cli import assert_cli_error, invoke_main, isolated_cpu_fabric, train_arguments
from tests.training import save_initial, single_thread, tiny_data, train_config, workspace


class LearningRateBoundaryTests(unittest.TestCase):
    def test_learning_rate_before_at_and_after_warmup(self):
        # The ADR reaches 0.04 in 250 equal increments of 0.00016 and then stays there.
        for updates in range(1, 251):
            with self.subTest(updates=updates):
                actual = train.learning_rate(0.04, updates - 1, lr_schedule="constant", completed_steps=0, total_steps=1)
                self.assertAlmostEqual(actual, updates * 0.00016, delta=1e-15)
        for step in (250, 10_000):
            with self.subTest(optimizer_steps=step):
                actual = train.learning_rate(0.04, step, lr_schedule="constant", completed_steps=0, total_steps=1)
                self.assertAlmostEqual(actual, 0.04, delta=1e-15)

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
        args[args.index("--weight-decay-targets") + 1] = "weights"
        rates = []

        def record_rates(optimizer, _args, _kwargs):
            rates.append([group["lr"] for group in optimizer.param_groups])

        with isolated_cpu_fabric(), register_optimizer_step_pre_hook(record_rates):
            train.train_new(*train_config(args))
        self.assertEqual(len(rates), 2)
        for step, expected in enumerate((0.01 / 250, 0.02 / 250)):
            with self.subTest(step=step + 1):
                self.assertEqual(len(rates[step]), 2)
                torch.testing.assert_close(rates[step], [expected, expected], rtol=0, atol=1e-15)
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
