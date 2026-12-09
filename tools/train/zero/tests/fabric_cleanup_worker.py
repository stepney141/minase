"""torchrunのCPUワーカーで、正常終了時だけglooのプロセス群を破棄することを確かめる。"""

import sys
import unittest

import torch
import torch.distributed as distributed

from minase_zero.train import training_fabric
from tests.strict_run import run


class FabricCleanupTests(unittest.TestCase):
    def test_exception_preserves_process_group_and_propagates(self):
        for error in (ValueError("non-finite loss"), KeyboardInterrupt()):
            with self.subTest(error=type(error).__name__):
                try:
                    with self.assertRaises(type(error)) as raised:
                        with training_fabric("cpu", "fp32") as fabric:
                            self.assertEqual(fabric.world_size, 1)
                            self.assertEqual(distributed.get_backend(), "gloo")
                            raise error
                    self.assertIs(raised.exception, error)
                    self.assertTrue(distributed.is_initialized())
                    distributed.barrier()
                finally:
                    if distributed.is_initialized():
                        distributed.destroy_process_group()

    def test_success_destroys_process_group(self):
        try:
            with training_fabric("cpu", "fp32"):
                self.assertTrue(distributed.is_initialized())
            self.assertFalse(distributed.is_initialized())
        finally:
            if distributed.is_initialized():
                distributed.destroy_process_group()


class FabricDDPTests(unittest.TestCase):
    def test_buffers_are_broadcast_from_rank_zero_before_forward(self):
        class Probe(torch.nn.Module):
            def __init__(self):
                super().__init__()
                self.weight = torch.nn.Parameter(torch.ones(()))
                self.register_buffer("offset", torch.zeros(()))

            def forward(self, value):
                return value * self.weight + self.offset

        with training_fabric("cpu", "fp32") as fabric:
            self.assertEqual(fabric.world_size, 2)
            probe = Probe()
            wrapped = fabric.strategy.setup_module(probe)
            self.assertIs(wrapped.find_unused_parameters, True)
            self.assertIs(wrapped.broadcast_buffers, True)
            # Give ranks distinct buffers *after* construction, so broadcasting
            # once at DDP initialization cannot satisfy this assertion.
            probe.offset.fill_(17 if fabric.global_rank == 0 else 31)
            self.assertEqual(wrapped(torch.tensor(5.0)).item(), 22)


if __name__ == "__main__":
    suite = unittest.defaultTestLoader.loadTestsFromNames(sys.argv[1:], module=sys.modules[__name__])
    raise SystemExit(run(suite))
