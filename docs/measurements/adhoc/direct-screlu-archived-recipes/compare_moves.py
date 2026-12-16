"""Contrast integer and unquantized values on common boards and pairs of legal replies."""

import json
import runpy
import subprocess
import sys
from pathlib import Path

import numpy as np


def rows(source):
    return [json.loads(s) for s in source.read_bytes().splitlines()]


def with_generations(source, folder, ages):
    api = runpy.run_path(str(Path(__file__).with_name("validation.py")))
    rename = runpy.run_path(str(ages / "ages.py"))["rename"]
    models = api["read"](source)["models"]
    assert models[-1]["key"] == "g"
    reference = Path(models[-1]["network"]).read_bytes()
    for gen, key, expected, digest, sha in [
        (
            1,
            "t",
            8667,
            "2b706e3ff69bc15561442cbf9c1b96210847930ff80713bd05155c85a5a95e1a",
            "5f7e2d966883b35984794782b2589354de1bb3fa6d9501ffd75c947ca57481a7",
        ),
        (
            2,
            "g2",
            18891,
            "9e0fc709dadc44b49f1c9b7438228f6721cf2143aac391380750a5a4fc91cd0a",
            "6776a761bc6db3e118a65f2a0cc4d6889840040def989638d81cf142136b9573",
        ),
    ]:
        src = Path("data/nnue-generation-iteration") / f"gen-{gen}" / "train"
        saved = src / "best.npz"
        assert api["digest"](saved) == digest
        assert api["read"](src / "summary.json")["selected_superbatch"] == 3
        settings = api["read"](src / "config.json")["settings"]
        ck = folder / (key + ".npz")
        api["copy_checkpoint"](saved, ck, settings, expected)
        net = folder / (sha + ".bin")
        with net.open("xb") as out:
            out.write(rename((src / "nnue.bin").read_bytes(), reference))
        assert api["digest"](net) == sha
        models.append(dict(key=key, checkpoint=str(ck), sha256=sha, network=str(net)))
    spec = folder / "moves.json"
    with spec.open("x") as out:
        json.dump(dict(models=models), out)
    return spec


def run(binary, original, app, fixed, search, folder, ages):
    spec = with_generations(original, folder, ages)
    cases, labels = runpy.run_path(str(app / "score.py"))["read"]()
    teacher = {i for i, _, _ in labels}
    a, b = (rows(search / (key + ".jsonl")) for key in ["gen3", "corrected"])
    assert len(teacher) == len(a) == len(b) == 8624
    picked, excluded, same = {}, 0, 0
    visited = set()
    for x, y in zip(a, b, strict=True):
        i = x[0]
        assert y[0] == i and i not in visited
        visited.add(i)
        assert {x[1], y[1]} <= {"cp", "mate"}
        if "mate" in {x[1], y[1]}:
            excluded += 1
        elif x[-1] == y[-1]:
            same += 1
        else:
            picked[i] = [x[-1], y[-1]]
    assert visited == teacher
    request = "".join(
        json.dumps([i, c["moves"], picked[i] if i in picked else []]) + "\n"
        for i, c in enumerate(cases)
    )
    log = folder / "values.jsonl"
    with log.open("xb") as out:
        subprocess.run([binary, "positions", spec], input=request.encode(), stdout=out, check=True)
    header, *records = rows(log)
    keys = header["keys"]
    assert keys == ["x", "xl", "e2", "y", "e22", "y2", "g", "t", "g2"]
    assert len(records) == len(cases) == 12127
    previous = [json.loads((fixed / f"gen{g}.json").read_bytes())["evaluation"] for g in (3, 1, 2)]
    assert all(len(s) == len(records) for s in previous)
    samples, pairs, terminal, scores = [], [], 0, []
    for i, (index, pre, after) in enumerate(records):
        assert index == i and [v[i] for v in previous] == [r[1] for r in pre[-3:]]
        scores.append(pre)
        if i not in picked:
            assert not after
            continue
        assert len(after) == 2
        if None in after:
            terminal += 1
            continue
        # Lower evaluation for the responding player is better for the mover.
        samples.append(i)
        pairs.append(np.array(after[1]) - np.array(after[0]))
    assert len(samples) + terminal == len(picked)
    values = np.array(scores)[:, :, :2]
    saturation = np.array(scores)[:, :, 2:] / [512, 15, 15, 32]
    assert (saturation >= 0).all() and (saturation <= 1).all()
    delta = np.array(pairs)[:, :, :2]
    assert values.shape == (12127, len(keys), 2) and delta.shape == (len(samples), len(keys), 2)
    assert np.isfinite(delta).all() and np.isfinite(values).all()
    info = dict(shared=8624, same=same, mate=excluded, terminal=terminal, distinct=len(samples))
    assert sum(info[k] for k in ("same", "mate", "terminal", "distinct")) == 8624
    cp = {i for i, kind, _ in labels if kind == "cp"}
    gain = np.array([c["lead"] for c in cases])
    valid = np.array([i in cp for i in range(len(cases))])
    design = np.array(
        [
            [1, c["lead"] / 1000, c["own_near"], c["enemy_near"], c["plies_to_end"] / 100]
            for c in cases
        ]
    )
    diff = values[:, :, 1] - values[:, :, 0]
    out = {"counts": info, "absolute": {}, "regression": {}, "rounding": {}}
    out["caps"] = {"all": dict(zip(keys, saturation.mean(axis=0).tolist(), strict=True))}
    for j, k in enumerate(keys):
        d = diff[:, j]
        out["absolute"][k] = dict(
            mean=d.mean(), mae=np.abs(d).mean(), sd=d.std(), maximum=np.abs(d).max()
        )
    for name, mask in [("small", valid & (np.abs(gain) < 1500)), ("ahead", valid & (gain >= 3000))]:
        assert mask.sum() == {"small": 2000, "ahead": 4366}[name]
        out["caps"][name] = dict(zip(keys, saturation[mask].mean(axis=0).tolist(), strict=True))
        columns = values[mask].reshape(mask.sum(), 2 * len(keys))
        coef = np.linalg.lstsq(design[mask], columns, rcond=None)[0]
        assert (coef[1] > 0).all()
        out["regression"][name] = {
            "slope": dict(zip(keys, (coef[1] / 1000).reshape(len(keys), 2).tolist(), strict=True)),
            "near": dict(
                zip(keys, (1000 * coef[2] / coef[1]).reshape(len(keys), 2).tolist(), strict=True)
            ),
        }

    def order(x, y):
        return dict(
            reversed=int((x * y < 0).sum()),
            tied_before=int((x == 0).sum()),
            tied_after=int((y == 0).sum()),
            positive_before=int((x > 0).sum()),
            positive_after=int((y > 0).sum()),
        )

    for j, k in enumerate(keys):
        out["rounding"][k] = order(*delta[:, j, :].T)
    out["models"] = {}
    for left, right in [
        ("x", "xl"),
        ("e2", "x"),
        ("y", "e2"),
        ("y2", "e22"),
        ("g", "y"),
        ("g", "g2"),
        ("g2", "t"),
    ]:
        i, j = keys.index(left), keys.index(right)
        out["models"][left + "-" + right] = {
            "unquantized": order(delta[:, i, 0], delta[:, j, 0]),
            "integer": order(delta[:, i, 1], delta[:, j, 1]),
            "integer_mae": np.abs(values[:, i, 1] - values[:, j, 1]).mean(),
        }
    print(json.dumps(out, allow_nan=False, sort_keys=True, indent=2))


if __name__ == "__main__":
    run(*map(Path, sys.argv[1:]))
