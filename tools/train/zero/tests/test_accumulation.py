"""単一CPUで勾配累積の算術、移動統計、および非有限の損失の拒否を検証する。"""

import copy
from dataclasses import replace
import unittest
from unittest.mock import patch

from lightning_fabric import Fabric
from lightning_fabric.strategies import SingleDeviceStrategy
import numpy as np
import torch

from minase_zero.data import read_file
from minase_zero.encoding import encode_planes, policy_mask
from minase_zero.net import TrainingLogits, ZeroNet
from minase_zero.train import (
    LOSS_NAMES, PolicyTargets, accumulate_gradients, compile_training, compute_training_losses, total_loss,
)

from tests.cli import ZERO
from tests.training import single_thread, tiny_data, workspace


class AccumulationTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.data, _ = read_file(ZERO / "fixtures/zero-selfplay-small.mnsd")

    def setUp(self):
        threads = torch.get_num_threads()
        torch.set_num_threads(1)
        self.addCleanup(torch.set_num_threads, threads)
        self.fabric = Fabric(accelerator="cpu", devices=1, num_nodes=1, precision="32-true",
                             strategy=SingleDeviceStrategy(device=torch.device("cpu")))
        self.fabric.launch()
        with torch.random.fork_rng(devices=[]):
            torch.random.default_generator.manual_seed(23)
            self.network = ZeroNet(1, 4).train()
        self.reference = copy.deepcopy(self.network)
        optimizer = torch.optim.SGD(self.network.parameters(), lr=0.01)
        compiled = compile_training(self.network)
        self.model, self.optimizer = self.fabric.setup(compiled, optimizer, _reapply_compile=False)
        self.config = {"batch_size": 16, "micro_batch_size": 4, "precision": "fp32", "value_lambda": 0.333}
        self.mask = torch.from_numpy(policy_mask())
        self.batches = np.flatnonzero(~self.data.validation)[:16].reshape(4, 4)

    def reference_batch(self, batch):
        inputs = encode_planes(*(torch.from_numpy(column[batch])
                                 for column in (self.data.boards, self.data.sides, self.data.lions)))
        rows, labels, probabilities = [], [], []
        for row, position in enumerate(batch):
            start, stop = self.data.policy_offsets[position:position + 2]
            candidates = self.data.policy_labels[start:stop]
            rows.extend([row] * len(candidates))
            labels.extend(candidates.tolist())
            probabilities.extend(self.data.policy_probabilities[start:stop].tolist())
        policy = PolicyTargets(torch.tensor(rows), torch.tensor(labels), torch.tensor(probabilities))
        return inputs, policy, torch.tensor(self.data.results[batch]), torch.tensor(self.data.values[batch])

    def accumulate(self):
        return accumulate_gradients(self.fabric, self.model, self.optimizer, self.data, self.batches,
                                    self.config, self.mask, 0)

    def test_gradients_are_the_mean_and_statistics_update_for_every_microbatch(self):
        # 各ミクロバッチを独立したネットで微分し、その勾配の算術平均を参照値とする。
        expected_gradients = {name: torch.zeros_like(value) for name, value in self.reference.named_parameters()}
        expected_losses = torch.zeros(len(LOSS_NAMES))
        for batch in self.batches:
            reference = copy.deepcopy(self.reference)
            inputs, policy, results, values = self.reference_batch(batch)
            losses = compute_training_losses(
                reference.forward_logits(inputs), policy, results, values, 0.333, self.mask,
            )
            total_loss(losses).backward()
            for name, parameter in reference.named_parameters():
                expected_gradients[name] += parameter.grad / 4
            expected_losses += torch.stack([loss.detach() for loss in losses]) * 4
            # 推論用の移動統計は、ミクロバッチごとのPyTorchの既定更新を順に適用する。
            with torch.no_grad():
                self.reference.forward_logits(inputs)
        expected_buffers = dict(self.reference.named_buffers())
        actual_losses = self.accumulate()
        torch.testing.assert_close(actual_losses, expected_losses)
        for name, parameter in self.network.named_parameters():
            torch.testing.assert_close(parameter.grad, expected_gradients[name])
        for name, value in self.network.named_buffers():
            torch.testing.assert_close(value, expected_buffers[name])
            if name.endswith("num_batches_tracked"):
                self.assertEqual(value.item(), 4)
        self.accumulate()
        for name, parameter in self.network.named_parameters():
            torch.testing.assert_close(parameter.grad, expected_gradients[name])
        for name, value in self.network.named_buffers():
            if name.endswith("num_batches_tracked"):
                self.assertEqual(value.item(), 8)

    def test_training_batches_do_not_read_legal_move_columns(self):
        optimizer = torch.optim.SGD(self.reference.parameters(), lr=0.01)
        model, optimizer = self.fabric.setup(compile_training(self.reference), optimizer, _reapply_compile=False)
        expected = self.accumulate()
        without_legal = replace(self.data, legal_offsets=None, legal_labels=None)
        actual = accumulate_gradients(self.fabric, model, optimizer, without_legal, self.batches,
                                      self.config, self.mask, 0)
        torch.testing.assert_close(actual, expected)
        for (_, parameter), (name, reference) in zip(self.network.named_parameters(),
                                                      self.reference.named_parameters(), strict=True):
            self.assertIsNotNone(parameter.grad, name)
            self.assertIsNotNone(reference.grad, name)
            torch.testing.assert_close(reference.grad, parameter.grad)

    def test_each_forward_disables_backward_autocast_and_restores_the_callers_setting(self):
        settings = []

        def observe_forward(_model, _args):
            settings.append(torch._functorch.config.backward_pass_autocast)

        with torch._functorch.config.patch(backward_pass_autocast="same_as_forward"):
            with self.model.register_forward_pre_hook(observe_forward):
                self.accumulate()
                self.accumulate()
            self.assertEqual(torch._functorch.config.backward_pass_autocast, "same_as_forward")
        self.assertEqual(settings, ["off"] * 8)


class FiniteLossTests(unittest.TestCase):
    def test_every_loss_is_checked_including_the_monitoring_value_result(self):
        class ConstantLogits(torch.nn.Module):
            def __init__(self):
                super().__init__()
                self.value = torch.nn.Parameter(torch.tensor(1.0))

            def forward(self, inputs):
                return TrainingLogits(self.value.expand(len(inputs), 35_856), self.value.expand(len(inputs), 1))

        single_thread(self)
        root = workspace(self)
        data, _ = read_file(tiny_data(root / "one-position.mnsd", (3,)))
        device = torch.device("cpu")
        fabric = Fabric(accelerator="cpu", devices=1, strategy=SingleDeviceStrategy(device=device))
        probe = ConstantLogits()
        model, optimizer = fabric.setup(probe, torch.optim.SGD(probe.parameters(), lr=0.01))
        config = {"batch_size": 1, "micro_batch_size": 1, "precision": "fp32", "value_lambda": 0.333}
        batches = np.array([[0]], dtype=np.int64)
        mask = torch.from_numpy(policy_mask())
        for index, name in enumerate(("policy", "value", "value_result")):
            for nonfinite in (float("nan"), float("inf")):
                with self.subTest(loss=name, value=nonfinite):
                    # Keep a gradient path so starting backward before rejection is observable.
                    losses = [probe.value] * 3
                    losses[index] = probe.value * nonfinite
                    with patch("minase_zero.train.compute_training_losses", return_value=tuple(losses)):
                        with self.assertRaisesRegex(ValueError, "non-finite training loss at update 1, rank 0"):
                            accumulate_gradients(fabric, model, optimizer, data, batches, config, mask, 0)
                    self.assertIsNone(probe.value.grad)
