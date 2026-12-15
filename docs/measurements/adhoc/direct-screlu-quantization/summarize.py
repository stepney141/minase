"""Compare saturation and the scale-normalized approach coefficients on identical positions."""

import json
import runpy
import struct
import sys
from pathlib import Path

import numpy as np


def direct(source, dest, values, records, name):
    api = runpy.run_path(str(source / "adhoc/direct-screlu-correction-and-piece-removal/source.py"))
    raw = api["payload"](name, dest)
    model = api["sections"](raw)
    matrix = np.frombuffer(model["transformer"], dtype="<i2").reshape((13680, 128))
    bias = np.asarray(model["biases"])
    head = np.asarray(model["head"][:-1])
    mid = np.array(model["linear_midgame"])
    end = np.array(model["linear_endgame"])
    scale = round(struct.unpack_from("<f", raw, 108)[0] * 65536 / (127 * 4096))
    expected = json.loads(
        (values / ("base.json" if name == "before" else name + ".json")).read_bytes()
    )
    saturated = []
    for i, x in enumerate(records):
        own, other = x["indices"]
        assert len(own) == len(other) and x["pieces"] <= len(own) <= x["pieces"] + 1
        a = np.concatenate([bias + matrix[idx].sum(axis=0, dtype=np.int64) for idx in (own, other)])
        saturated.append([(a <= 0).sum(), (a >= 127).sum()])
        dot = (np.clip(a, 0, 127) ** 2 >> 7) @ head + model["head"][-1]
        non = (dot * scale + 32768) >> 16
        q = max(0, min(90, x["pieces"] - 2))
        linear = int((q * mid[own].sum() + (90 - q) * end[own].sum()) / 720)
        assert non == expected["nonlinear"][i] and linear == expected["linear"][i]
        assert non + linear == expected["evaluation"][i]
    return np.asarray(saturated) / 256


def components(values, size):
    outputs = []
    for name in ("gen3", "v260", "base", "corrected"):
        data = json.loads((values / (name + ".json")).read_bytes())
        total = np.asarray(data["evaluation"])
        if name == "gen3":
            scale = np.asarray(data["fv-scale"])
            linear = np.asarray(data["psqt"]) / scale
            rest = np.asarray(data["dense"]) / scale
        else:
            linear = np.asarray(data["linear"])
            rest = np.asarray(data["nonlinear"])
        rounding = total - linear - rest
        assert np.all(np.abs(rounding) < 1) and len(total) == size
        outputs.extend((total, linear, rest, rounding))
    return np.column_stack(outputs)


def describe(c):
    return [float(c[0]), *np.quantile(c[1:], [0.025, 0.975]).tolist()]


def estimate(mask, x, y, group, cases, model):
    # Reuse each resample across networks and across parts of an evaluation.
    w = np.vstack([np.ones(20), np.random.default_rng(1).multinomial(20, [1 / 20] * 20, 10000)])

    def matrix(b):
        cross = []
        for i in range(20):
            m = mask & (group == i)
            assert m.any()
            cross.append(x[m].T @ b[m])
        return np.einsum("ng,gij->nij", w, np.stack(cross))

    beta = np.linalg.solve(matrix(x), matrix(y))
    names = ["gen3", "v260", "base", "corrected"]
    points = beta[:, 1, 2::4] / 1000
    assert (points > 0).all()
    # Use the full evaluation's material coefficient as the common denominator for its parts.
    per = beta[:, 2, 2:].reshape(len(w), 4, 4) / points[:, :, None]
    assert np.allclose(per[:, :, 0], per[:, :, 1:].sum(axis=2))
    picked = [r for m, r in zip(mask, cases, strict=True) if m]
    own = 1000 * beta[:, 2, :2] / beta[:, 1, :2]
    assert (beta[:, 1, :2] > 0).all()
    for i in [0, 1]:
        assert abs(own[0, i] - model["fit"](picked, y[mask, i])["own_near_in_material"]) < 1e-7
    for j in range(4):
        value = model["fit"](picked, y[mask, 2 + 4 * j])["own_near_in_material"]
        assert abs(per[0, j, 0] - value) < 1e-7
    assert np.allclose(per[:, 0, 0], own[:, 1])
    result = {"before_after": own[0].tolist(), "change": describe(own[:, 1] - own[:, 0])}

    def breakdown(arr):
        return {
            n: describe(q)
            for n, q in zip(("total", "linear", "nonlinear", "rounding"), arr.T, strict=True)
        }

    result["components"] = {name: breakdown(per[:, j, :]) for j, name in enumerate(names)}
    result["corrected_minus_gen3"] = breakdown(per[:, 3] - per[:, 0])
    return result


def stats(source, gen3, values, work, legacy):
    model = runpy.run_path(str(legacy))
    fit = runpy.run_path(str(gen3 / "fit.py"))
    cases, labels = runpy.run_path(str(gen3 / "score.py"))["read"]()
    records = [json.loads(s) for s in (work / "comparison.jsonl").read_bytes().splitlines()]
    assert len(cases) == len(records)
    old = direct(source, work, values, records, "v260")
    before = direct(source, work, values, records, "before")
    after = direct(source, work, values, records, "corrected")
    assert np.array_equal(before, after)
    layers = np.asarray([r["sat"] for r in records]) / np.array([512, 15, 15, 32])[:, None]
    assert np.all((layers >= 0) & (layers <= 1)) and np.all(layers.sum(axis=2) <= 1)
    quantized = np.array([r["integer"] for r in records])
    full = np.array([r["score"] for r in records])
    delta = quantized - full
    lead = np.array([r["lead"] for r in cases])
    group = fit["groups"](model, cases)
    cp = np.zeros(len(lead), bool)
    cp[[i for i, k, _ in labels if k == "cp"]] = True

    def summarize(mask):
        row = {
            "n": int(mask.sum()),
            "mae": float(abs(delta[mask]).mean()),
            "signed": float(delta[mask].mean()),
            "maximum": float(abs(delta[mask]).max()),
            "saturation": layers[mask].mean(axis=0).tolist(),
            "v260": old[mask].mean(axis=0).tolist(),
            "direct": after[mask].mean(axis=0).tolist(),
        }
        return row

    x = np.asarray(
        [
            [1, r["lead"] / 1000, r["own_near"], r["enemy_near"], r["plies_to_end"] / 100]
            for r in cases
        ]
    )
    y = np.column_stack((full, quantized, components(values, len(cases))))
    assert np.array_equal(y[:, 1], y[:, 2])
    output = {"all": summarize(np.ones(len(cases), bool))}
    for name, test in model["BANDS"].items():
        mask = cp & test(lead)
        result = summarize(mask)
        result.update(estimate(mask, x, y, group, cases, model))
        output[name] = result
    print(json.dumps(output, allow_nan=False))


if __name__ == "__main__":
    stats(*map(Path, sys.argv[1:]))
