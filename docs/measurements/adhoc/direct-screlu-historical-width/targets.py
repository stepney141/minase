"""Compare saved targets, calibration and initialization on the same 30 teacher files."""

import json
import runpy
import subprocess
import sys
from pathlib import Path

import numpy as np

DIRECT = Path("data/nnue-early-best-epoch")
PAIR = Path("data/nnue-architecture-revision")
NETS = {
    "d0b": DIRECT / "d0b-repro",
    "fixed": DIRECT / "no-lookahead-fixed-scale",
    "raw": DIRECT / "no-lookahead",
    "large": PAIR / "train",
    "small": PAIR / "train-init",
}


def load(p):
    return runpy.run_path(str(p))


def binary(d):
    net = PAIR / "train-i16" if d == PAIR / "train" else d
    return net / "nnue.bin"


def metadata():
    assert json.loads((PAIR / "train-i16/reexport.json").read_bytes())["best_epoch"] == 3
    reference = []
    for i, d in enumerate(NETS.values()):
        cfg = json.loads((d / "config.json").read_bytes())
        prep = cfg["preprocessing"]
        params = cfg["settings"]
        inputs = cfg["inputs"]
        assert len(inputs["files"]) == 30
        assert json.loads((d / "summary.json").read_bytes())["best_epoch"] == [2, 17, 17, 3, 3][i]
        assert params.pop("width") == (128 if i < 3 else 256)
        assert params.pop("head") == ("direct-screlu" if i < 3 else "pairwise-l16-l32")
        assert params.pop("initial_standard_deviation") == (0.05 if i < 4 else 0.004936240613460541)
        assert params.pop("lookahead_plies") == (40 if i == 0 else None)
        assert params.pop("lookahead_gamma") == (0.9 if i == 0 else None)
        assert prep["teacher_cp_per_logit"] == [1007.4941198261047 if i < 2 else 1039.5786170404363]
        assert ("init_pst" in inputs) == (i < 3)
        if i == 0:
            pst = inputs["init_pst"]
        if i < 3:
            assert inputs["init_pst"] == pst
        keys = (
            "cp_per_logit",
            "training_indices_sha256",
            "validation_indices_sha256",
            "training_positions",
            "validation_positions",
        )
        reference.append([params, inputs["base"], inputs["files"], [prep[k] for k in keys]])
    assert all(r == reference[0] for r in reference)
    assert (NETS["d0b"] / "nnue.bin").read_bytes() == Path(
        "data/nnue-hidden-layer-train/d0b/nnue.bin"
    ).read_bytes()


def values(folder, quant, heads):
    direct = load(heads / "evaluate.py")
    pair = load(Path(__file__).with_name("values.py"))
    entries = [json.loads(t) for t in (quant / "comparison.jsonl").open()]
    assert len(entries) == 12127
    indices = [tuple(np.array(a, dtype=int) for a in r["indices"]) for r in entries]
    q = np.clip(np.array([r["pieces"] for r in entries]) - 2, 0, 90)
    for name, d in NETS.items():
        if d.parent == DIRECT:
            p, t, scale, ends = direct["unpack"](d, "direct-screlu")
            a = direct["score"](p, scale, ends, q, indices, False)
            z = direct["score"](t, scale, ends, q, indices, True)
            a = dict(first=a["input"], total=a["total"])
        else:
            p, t, scale = pair["restore"](256, d / "best.npz", binary(d))
            a = pair["score"](p, indices, q, scale, False)
            z = pair["score"](t, indices, q, scale, True)
        assert scale == 1072.6529541015625
        np.savez(folder / (name + ".npz"), integer=z["total"], **a)
        print(name, len(z["total"]), flush=True)


def probe(folder, h, w, mode):
    assert mode in ("regular", "checked")
    source = h / ("all.jsonl" if mode == "regular" else "sample.jsonl")
    for name, d in NETS.items():
        if name == "d0b":
            continue
        program = (
            h / "ref" / ("d0b-" + mode)
            if d.parent == DIRECT
            else w / "ref" / ("choice" if mode == "regular" else "checked")
        )
        with source.open("rb") as src, (folder / f"{name}-{mode}.jsonl").open("xb") as out:
            subprocess.run([program, binary(d)], stdin=src, stdout=out, check=True)
        print(name, mode, flush=True)


def compare(folder, h, gen, app, audit):
    study = load(gen / "study.py")
    stats = load(Path(__file__).with_name("report.py"))
    model = load(audit)
    rows, labels = load(app / "score.py")["read"]()
    options = [json.loads(line) for line in (gen / "options.jsonl").open()]
    assert [r["index"] for r in options] == [i for i, _, _ in labels]
    cases = [o for o in options if rows[o["index"]]["lead"] >= 3000]
    allidx = [o["index"] for o in cases]
    idx = [i for i, k, _ in labels if k == "cp" and rows[i]["lead"] >= 3000]
    assert len(allidx) == 4621 and len(idx) == 4366 and set(idx) <= set(allidx)
    groups = load(app / "fit.py")["groups"](model, rows)
    values = {}
    moves = {}
    summary = {}
    for name in NETS:
        src = h if name == "d0b" else folder
        rd = [json.loads(x) for x in (src / f"{name}-regular.jsonl").open()]
        checked = [json.loads(x) for x in (src / f"{name}-checked.jsonl").open()]
        assert rd[::1000] == checked and len(checked) == 5
        assert allidx == [r["index"] for r in rd]
        with np.load(folder / f"{name}.npz") as data:
            assert data["integer"][allidx].tolist() == [m["value"] for m in rd]
            v = {k: data[k][idx] for k in data}
        values[name] = v
        assert all(
            r["best"] in c["legal"] and 0 <= r["nodes"] <= 20000
            for c, r in zip(cases, rd, strict=True)
        )
        moves[name] = [r["best"] for r in rd]
        summary[name] = dict(
            quality=stats["accuracy"](v), zero_depth=sum(r["depth"] == 0 for r in rd)
        )
    pairs = {}
    names = list(NETS)
    for new, base in zip(names[1:], names[:-1], strict=True):
        record = stats["fit"](
            [rows[i] for i in idx], [values[new], values[base]], groups[idx], model, study
        )
        if new != "large":
            pair = np.asarray([moves[new], moves[base]]).T
            for key, n in [("enter", 4335), ("quiet", 4227)]:
                result = stats["statistic"](pair, groups[allidx], cases, key, study)
                assert result["n"] == n
                record[key] = result
        pairs[f"{new}-{base}"] = record
    diff = {name: v["full"]["integer"] for name, v in pairs.items()}
    print(json.dumps(dict(data=summary, pairs=pairs, differences=diff), allow_nan=False))


if __name__ == "__main__":
    metadata()
    act = sys.argv[1]
    args = list(map(Path, sys.argv[2:]))
    if act == "score":
        values(*args)
    elif act in ("regular", "checked"):
        probe(*args, act)
    elif act == "compare":
        compare(*args)
    else:
        raise ValueError(act)
