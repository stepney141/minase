"""本番の勾配累積をtorchrunで呼び、クリップ前の勾配を保存する。"""

from pathlib import Path
import sys
from unittest.mock import patch

import numpy as np
import torch
from torch.distributed.algorithms.ddp_comm_hooks.default_hooks import allreduce_hook

from minase_zero.data import rank_microbatches, read_replay_buffer
from minase_zero.encoding import policy_mask
from minase_zero.net import ZeroNet
from minase_zero.train import accumulate_gradients, compile_training, training_fabric


def main():
    out = Path(sys.argv[1])
    config = {"batch_size": 16, "micro_batch_size": 4, "precision": "fp32", "value_lambda": 0.333}
    with training_fabric("cpu", "fp32") as fabric:
        torch.manual_seed(23)
        network = ZeroNet(1, 16).train()
        optimizer = torch.optim.SGD(network.parameters(), lr=0.01, momentum=0.9, nesterov=True)
        compiled = compile_training(network)
        model, optimizer = fabric.setup(compiled, optimizer, _reapply_compile=False)
        data, _, selected, retained = read_replay_buffer(
            ["fixtures/zero-selfplay-small.mnsd"], ["fixtures/zero-selfplay-small.mnsd"], 42,
            samples="latest", sample_multiplier=1, rank=fabric.global_rank, world_size=fabric.world_size,
            batch_size=16, micro_batch_size=4, replay_threads=1,
        )
        training_rows = np.flatnonzero(~data.validation)
        assigned = rank_microbatches(selected[:16], 16, 4, fabric.global_rank, fabric.world_size)[0]
        batches = training_rows[np.searchsorted(retained, assigned)]
        backwards = 0
        synchronized = []
        backward = fabric.backward

        def numbered_backward(*args, **kwargs):
            nonlocal backwards
            backwards += 1
            return backward(*args, **kwargs)

        def record_synchronization(group, bucket):
            synchronized.append(backwards)
            return allreduce_hook(group, bucket)

        if fabric.world_size > 1:
            model._forward_module.register_comm_hook(torch.distributed.group.WORLD, record_synchronization)
        with patch.object(fabric, "backward", side_effect=numbered_backward):
            sums = accumulate_gradients(fabric, model, optimizer, data, batches, config, torch.from_numpy(policy_mask()), 0)
        torch.save({"gradients": {name: parameter.grad for name, parameter in network.named_parameters()},
                    "loss_sums": sums, "synchronized_backwards": synchronized}, out / f"rank-{fabric.global_rank}.pt")


if __name__ == "__main__":
    main()
