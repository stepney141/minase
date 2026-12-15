"""Replay choices using the original four versions of the NNUE output function."""

import json
import runpy
import subprocess
import sys
from pathlib import Path

import numpy as np


def positions(app, gen):
    rows, selected = runpy.run_path(str(app / "score.py"))["read"]()
    opts = [json.loads(x) for x in (gen / "options.jsonl").open()]
    assert [o["index"] for o in opts] == [i for i, _, _ in selected]
    items = [o for o in opts if rows[o["index"]]["lead"] >= 3000]
    assert len(items) == 4621
    assert sum(bool(o["enter"]) for o in items) == 4335
    assert sum(bool(o["quiet"]) for o in items) == 4227
    return rows, items


def prepare(folder, app, gen):
    rows, items = positions(app, gen)
    with (folder / "all.jsonl").open("x") as whole, (folder / "sample.jsonl").open("x") as sample:
        for n, o in enumerate(items):
            i = o["index"]
            prompt = {"index": i, "moves": rows[i]["moves"], "legal": sorted(o["legal"])}
            line = json.dumps(prompt, separators=(",", ":"))
            print(line, file=whole)
            if n % 1000 == 0:
                print(line, file=sample)


def probe(folder, build, name, mode, models):
    assert name in models["NAMES"] and mode in ("checked", "regular")
    filename = "sample.jsonl" if mode == "checked" else "all.jsonl"
    destination = folder / f"{name}-{mode}.jsonl"
    args = [build / (name + "-" + mode), models["BASE"] / name / "nnue.bin"]
    with (folder / filename).open() as src, destination.open("x") as out:
        subprocess.run(args, stdin=src, stdout=out, check=True)
    print(name, mode, flush=True)


def measure(x, g, source, count):
    study = runpy.run_path(str(source / "study.py"))
    interval = study["interval"]
    names = runpy.run_path(str(Path(__file__).with_name("evaluate.py")))["NAMES"]
    contrast = runpy.run_path(str(Path(__file__).with_name("analyze.py")))["differences"]
    n = np.bincount(g)
    assert len(n) == 20 and n.min() > 0 and len(x) == count
    w = np.vstack([np.ones(20), np.random.default_rng(1).multinomial(20, [1 / 20] * 20, 10000)])
    totals = np.stack([x[g == j].sum(axis=0) for j in range(20)])
    rates = (w @ totals) / (w @ n)[:, None]
    assert np.allclose(rates[0], x.mean(axis=0))
    return dict(
        n=len(x),
        counts=dict(zip(names, x.sum(axis=0).tolist(), strict=True)),
        rates={k: interval(v) for k, v in zip(names, rates.T, strict=True)},
        differences={k: interval(v) for k, v in contrast(rates).items()},
    )


def report(folder, gen, app, analysis, names):
    rows, items = positions(app, gen)
    idx = [o["index"] for o in items]
    group = runpy.run_path(str(app / "fit.py"))["groups"](runpy.run_path(str(analysis)), rows)[idx]
    ref = np.loadtxt(folder / "integers.txt", dtype=np.int64)[idx]
    assert ref.shape == (len(items), 4)
    moves = []
    result = {"n": len(items), "legal": sum(len(o["legal"]) for o in items), "observed": {}}
    for k, name in enumerate(names):
        all_rows = [json.loads(x) for x in (folder / f"{name}-regular.jsonl").open()]
        checks = [json.loads(x) for x in (folder / f"{name}-checked.jsonl").open()]
        assert len(checks) == 5 and checks == all_rows[::1000]
        assert [x["index"] for x in all_rows] == idx
        assert [x["value"] for x in all_rows] == ref[:, k].tolist()
        assert all(
            0 <= x["nodes"] <= 20000 and x["best"] in o["legal"]
            for o, x in zip(items, all_rows, strict=True)
        )
        result["observed"][name] = dict(
            zero=sum(x["depth"] == 0 for x in all_rows),
            nodes=sum(x["nodes"] for x in all_rows),
            mean_depth=sum(x["depth"] for x in all_rows) / len(items),
        )
        moves.append([x["best"] for x in all_rows])
    moves = np.array(moves).T
    for key, total in [("enter", 4335), ("quiet", 4227)]:
        valid = np.array([bool(o[key]) for o in items])
        x = np.array(
            [[move in o[key] for move in row] for row, o in zip(moves, items, strict=True)]
        )
        result[key] = measure(x[valid], group[valid], gen, total)
        result[key]["disagreement"] = {
            f"{names[j]}-{names[i]}": int((moves[valid, j] != moves[valid, i]).sum())
            for j in range(4)
            for i in range(j)
        }
    print(json.dumps(result, allow_nan=False))


def main(action, folder, *args):
    models = runpy.run_path(str(Path(__file__).with_name("evaluate.py")))
    if action == "prepare":
        prepare(folder, *map(Path, args))
    elif action == "probe":
        path, name, mode = args
        probe(folder, Path(path), name, mode, models)
    elif action == "report":
        report(folder, *map(Path, args), models["NAMES"])
    else:
        raise ValueError(action)


if __name__ == "__main__":
    main(sys.argv[1], Path(sys.argv[2]), *sys.argv[3:])
