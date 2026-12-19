"""Measure clipping, rounding and the approach coefficient on the audited positions."""

import json
import runpy
import subprocess
import sys
from hashlib import sha256
from pathlib import Path

import numpy as np


def inputs(work):
    audit = work / "docs/audits/gen3-network-against-v2-6-0-2026-12-06"
    approach = work / "docs/measurements/adhoc/direct-screlu-approach"
    old = runpy.run_path(str(audit / "analyze.py"))
    rows, labels = runpy.run_path(str(approach / "score.py"))["read"]()
    groups = runpy.run_path(str(approach / "fit.py"))["groups"](old, rows)
    moves = "".join(" ".join(r["moves"]) + "\n" for r in rows)
    cp = np.zeros(len(rows), bool)
    cp[[i for i, kind, _ in labels if kind == "cp"]] = True
    lead = np.array([r["lead"] for r in rows])
    bands = {k: cp & test(lead) for k, test in old["BANDS"].items()}
    assert len(rows) == 12127 and bands["lead>=3000"].sum() == 4366
    return moves, rows, old, groups, bands


def measure(path, fp, net, binary, moves):
    with path.open("x") as out:
        subprocess.run([binary, fp, net], text=True, input=moves, stdout=out, check=True)
    a = np.loadtxt(path)
    assert a.shape == (12127, 12) and np.isfinite(a).all()
    assert np.all(a[:, 0] == np.trunc(a[:, 0]))
    assert np.abs(a[:, 1] - a[:, 2:4].sum(axis=1)).max() < 0.01
    return a


def estimates(values, data, masks):
    _, rows, legacy, group, _ = data
    x = np.array(
        [
            [1, r["lead"] / 1000, r["own_near"], r["enemy_near"], r["plies_to_end"] / 100]
            for r in rows
        ]
    )
    weights = np.vstack(
        [np.ones(20), np.random.default_rng(1).multinomial(20, [1 / 20] * 20, 10000)]
    )

    def matrix(b, mask):
        cross = []
        for j in range(20):
            take = mask & (group == j)
            assert take.any()
            cross.append(x[take].T @ b[take])
        return np.einsum("ng,gij->nij", weights, np.stack(cross))

    stats = {}
    for name, mask in masks.items():
        y = np.column_stack([v[:, :4] for v in values.values()])
        coef = np.linalg.solve(matrix(x, mask), matrix(y, mask))
        material = coef[:, 1].reshape(len(weights), -1, 4) / 1000
        assert material[:, :, :2].min() > 0
        scale = material[:, :, [0, 1, 1, 1]]
        per = coef[:, 2].reshape(len(weights), -1, 4) / scale
        picked = [rows[k] for k in np.flatnonzero(mask)]
        by_net = {}
        for j, (tag, v) in enumerate(values.items()):
            for i in (0, 1):
                control = legacy["fit"](picked, v[mask, i])["own_near_in_material"]
                assert abs(control - per[0, j, i]) < 1e-7
            assert abs(per[0, j, 1] - per[0, j, 2:].sum()) < 0.01
            full = per[:, j]
            by_net[tag] = {
                "material": material[0, j, :2].tolist(),
                "coefficient": full[0].tolist(),
                "integer_interval": interval(full[:, 0]),
                "rounding": interval(full[:, 0] - full[:, 1]),
                "vs_published": interval(full[:, 0] - per[:, 0, 0]),
                **errors(v[mask]),
            }
        stats[name] = by_net
    return stats


def interval(a):
    return [float(a[0]), *np.quantile(a[1:], [0.025, 0.975]).tolist()]


def errors(v):
    sat = v[:, 4:].reshape(len(v), 4, 2) / np.array([512, 15, 15, 32])[:, None]
    assert sat.min() >= 0 and sat.sum(axis=2).max() <= 1
    err = v[:, 0] - v[:, 1]
    return {
        "n": len(v),
        "mae": float(abs(err).mean()),
        "signed": float(err.mean()),
        "maximum": float(abs(err).max()),
        "saturation": sat.mean(axis=0).tolist(),
    }


def control(folder, d, work, dest):
    files = work / "docs/measurements/adhoc/direct-screlu-quantization"
    fp = dest / "reference.npz"
    runpy.run_path(str(files / "export.py"))["checkpoint"](fp)
    net = folder / "g-b.bin"
    assert (
        sha256(net.read_bytes()).hexdigest()
        == "415020879b9086772acb168397dfa406a1432350c151f87b635b3f271153d1a9"
    )
    arr = measure(dest / "G.txt", fp, net, folder / "axes", d[0])
    effects = estimates({"G": arr}, d, d[4])
    coeff = effects["lead>=3000"]["G"]["coefficient"]
    assert np.allclose(coeff[:2], [50.3223724787181, 51.32339636253676], atol=1e-7, rtol=0)
    return {"all": {"G": errors(arr)}, **effects}


def run(folder, work, arm, dest):
    d = inputs(work)
    if arm == "G":
        dest.mkdir()
        result = control(folder, d, work, dest)
    else:
        key = folder / "diagnostics" / arm / "checks.json"
        guard = json.loads(key.read_bytes())
        values = {"G": np.loadtxt(dest / "G.txt")}
        for block, test in guard.items():
            if test["eligible"]:
                name = arm + "-" + block
                path = folder / "verified" / arm / (block + ".bin")
                assert sha256(path.read_bytes()).hexdigest() == test["sha"]
                fp = folder / (arm + "-checkpoints") / (block + ".npz")
                values[name] = measure(dest / (name + ".txt"), fp, path, folder / "axes", d[0])
        effects = estimates(values, d, d[4])
        result = {"all": {k: errors(v) for k, v in values.items()}, **effects}
    with (dest / (arm + ".json")).open("x") as f:
        json.dump(result, f, indent=2, allow_nan=False)
    for k, v in result["lead>=3000"].items():
        print(k, v["coefficient"], v["vs_published"], result["all"][k]["mae"])


if __name__ == "__main__":
    assert __debug__ and len(sys.argv) == 5
    run(Path(sys.argv[1]), Path(sys.argv[2]), sys.argv[3], Path(sys.argv[4]))
