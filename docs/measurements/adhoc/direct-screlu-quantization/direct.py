"""Reconstruct the floating point v2.6.0 reference evaluation from the epoch-17 checkpoint."""

import json
import runpy
import struct
import sys
from hashlib import sha256
from pathlib import Path

import numpy as np


def score(model, records):
    checkpoint = Path("data/nnue-early-best-epoch/no-lookahead/best.npz")
    assert (
        sha256(checkpoint.read_bytes()).hexdigest()
        == "72d4e4ec33155712ee64f3b52f139c7d107dce4076d354431a27308b110a37a1"
    )
    idx = np.arange(13680)
    row = idx // 12 * 6 + np.minimum(idx % 12, 11 - idx % 12)
    with np.load(checkpoint, allow_pickle=False) as f:

        def array(name):
            return f["weights." + name].astype(float)

        scale = float(f["cp_per_logit"].item())
        assert scale == struct.unpack_from("<f", model["header_excluding_checksum"], 108)[0]
        matrix = array("ft.embedding.weight").reshape(-1, 128)[row]
        rotated = idx % 12 >= 6
        matrix[rotated] = np.roll(matrix[rotated], 64, axis=1)
        bias = np.tile(array("head.biases").reshape(64), 2)
        output = np.tile(array("head.output_weights").reshape(2, 64), (1, 2)).ravel()
        b = float(array("head.output_bias").item())
        linear = array("linear.weight").reshape(-1, 2)[row]
        assert array("head.output_weights_end").size == array("head.hidden_weights").size == 0
    assert np.array_equal(
        np.rint(matrix * 127).ravel(), np.frombuffer(model["transformer"], dtype="<i2")
    )
    assert np.array_equal(np.rint(bias * 127), model["biases"])
    assert np.array_equal(np.rint(output * 4096), model["head"][:-1])
    assert round(b * 127 * 4096) == model["head"][-1]
    assert np.array_equal(np.rint(linear[:, 0] * 8), model["linear_midgame"])
    assert np.array_equal(np.rint(linear[:, 1] * 8), model["linear_endgame"])
    scores = []
    saturation = []
    for r in records:
        x = np.concatenate([matrix[a].sum(axis=0) + bias for a in r["indices"]])
        saturation.append([(x <= 0).sum(), (x >= 1).sum()])
        phi = min(90, max(0, r["pieces"] - 2)) / 90
        lin = linear[r["indices"][0]].sum(axis=0)
        value = phi * lin[0] + (1 - phi) * lin[1] + scale * ((x.clip(0, 1) ** 2) @ output + b)
        scores.append(value)
    return np.asarray(scores), np.asarray(saturation) / 256


def run(work, legacy, folder, source):
    data = runpy.run_path(str(legacy))
    cases, labels = runpy.run_path(str(source / "score.py"))["read"]()
    old = runpy.run_path(str(folder / "adhoc/direct-screlu-correction-and-piece-removal/source.py"))
    raw = (work / "v260.bin").read_bytes()
    assert sha256(raw).hexdigest() == old["SOURCES"]["v260"][1]
    records = [json.loads(x) for x in (work / "comparison.jsonl").read_bytes().splitlines()]
    assert len(records) == len(cases)
    values, sat = score(old["sections"](raw), records)
    baseline = np.asarray(
        json.loads(Path("data/audits", legacy.parent.name, "static-v2.6.0.json").read_bytes())
    )
    lead = np.array([p["lead"] for p in cases])
    used = np.zeros(len(records), bool)
    used[[i for i, k, _ in labels if k == "cp"]] = True
    results = {}

    def measure(mask):
        rows = [c for c, m in zip(cases, mask, strict=True) if m]
        delta = baseline[mask] - values[mask]
        coeff = [data["fit"](rows, x[mask])["own_near_in_material"] for x in (values, baseline)]
        return {
            "n": len(rows),
            "mae": float(abs(delta).mean()),
            "signed": float(delta.mean()),
            "maximum": float(abs(delta).max()),
            "saturation": sat[mask].mean(axis=0).tolist(),
            "before_after": coeff,
        }

    results["all"] = measure(np.ones(len(records), bool))
    for name, test in data["BANDS"].items():
        results[name] = measure(test(lead) & used)
    print(json.dumps(results, allow_nan=False))


if __name__ == "__main__":
    run(*map(Path, sys.argv[1:]))
