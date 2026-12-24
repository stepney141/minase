"""Observe the real training update's data rows or the one-step clipping result on each rank."""

import json
import os
from pathlib import Path
import sys
from unittest.mock import patch

import torch

from minase_zero import train
from minase_zero.__main__ import main


def record_rows(out):
    with out.open("w", encoding="utf-8") as stream:
        accumulate = train.accumulate_gradients

        def observe(fabric, model, optimizer, data, batches, config, mask, step):
            stream.write(json.dumps({"step": step, "rows": batches.tolist(),
                                     "files": data.file_indices.tolist(), "games": data.games.tolist()}) + "\n")
            stream.flush()
            return accumulate(fabric, model, optimizer, data, batches, config, mask, step)

        with patch.object(train, "accumulate_gradients", side_effect=observe):
            return main()


def record_clipping(out):
    return _record_clipping(out, include_gradients=False)


def _record_clipping(out, *, include_gradients):
    accumulate = train.accumulate_gradients
    observed = {}
    parameters = []

    def observe(fabric, model, optimizer, data, batches, config, mask, step):
        losses = accumulate(fabric, model, optimizer, data, batches, config, mask, step)
        parameters.extend(model.parameters())
        gradients = [parameter.grad.double() for parameter in parameters]
        if include_gradients:
            observed["preclip"] = gradients
        norm = sum(g.square().sum() for g in gradients).sqrt().item()
        observed["norm"] = norm
        observed["expected"] = []
        for parameter, gradient in zip(parameters, gradients, strict=True):
            before = parameter.detach().double()
            # The first update uses rate 25/250. With no initial momentum the
            # Nesterov direction is (1+0.9) times the clipped, decayed gradient.
            adjusted = gradient * (0.05 / (norm + 1e-6)) + 0.0001 * before
            observed["expected"].append(before - 0.1 * 1.9 * adjusted)
        return losses

    with patch.object(train, "accumulate_gradients", side_effect=observe):
        code = main()
    if code == 0:
        observed["updated"] = [parameter.detach() for parameter in parameters]
        torch.save(observed, out)
    return code


if __name__ == "__main__":
    mode, directory = sys.argv[1:3]
    del sys.argv[1:3]
    rank = int(os.environ["RANK"])
    root = Path(directory)
    if mode == "rows":
        raise SystemExit(record_rows(root / f"rows-{rank}.jsonl"))
    if mode == "clip":
        raise SystemExit(record_clipping(root / f"clip-{rank}.pt"))
    if mode == "synchronized-clip":
        raise SystemExit(_record_clipping(root / f"clip-{rank}.pt", include_gradients=True))
    raise ValueError(f"unknown update observation: {mode}")
