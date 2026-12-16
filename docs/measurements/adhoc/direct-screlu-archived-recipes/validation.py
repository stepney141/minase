"""Replay every validation position and verify both index lists and losses."""

import json
import math
import subprocess
import sys
from hashlib import sha256
from pathlib import Path
from zipfile import ZipFile

import numpy as np


def digest(path):
    return sha256(path.read_bytes()).hexdigest()


def read(path):
    return json.loads(path.read_bytes())


def copy_checkpoint(source, checkpoint, settings, expected):
    with ZipFile(source) as before, ZipFile(checkpoint, "x") as after:
        assert len(before.namelist()) == len(set(before.namelist()))
        for name in before.namelist():
            raw = before.read(name)
            if name == "meta.npy":
                assert raw.count(b'"feature_set":"P"') == 2
                raw = raw.replace(b'"feature_set":"P"', b'"feature_set":"A"')
            after.writestr(name, raw)
    with np.load(source, allow_pickle=False) as a:
        progress = json.loads(a["meta"].tobytes())["progress"]
        assert settings == progress["config"]["settings"]
        steps = int(a["step"].item())
        assert steps == progress["completed_steps"] == expected
    return steps


def prepare(root, out, key):
    saved = read(root / "epochs.json")["x" if key == "xl" else key]
    model = Path(saved["source"])
    config = read(model / "config.json")
    assert digest(model / "config.json") == saved["config_sha256"]
    assert digest(model / "summary.json") == saved["summary_sha256"]
    assert digest(model / "training.jsonl") == saved["log_sha256"]
    settings = config["settings"]
    assert settings["teacher_cp_per_logit"] == 733.1159421542734
    assert settings["lookahead_plies"] is None and settings["lookahead_gamma"] is None
    assert settings["batch"] == 16384 and settings["lambda"] == 1
    assert config["preprocessing"]["teacher_lambdas"] == [1.0]
    source = model / ("best.npz" if key == "x" else "latest.npz")
    checkpoint = out / (key + ".npz")
    steps = copy_checkpoint(
        source, checkpoint, settings, 17340 if key == "xl" else saved["batches"]
    )
    if key in ("x", "xl"):
        info = read(root / "networks.json")["best" if key == "x" else "latest"]
        assert digest(source) == info["source_sha256"] and steps == info["steps"]
        sha = info["sha256"]
        if key == "x":
            assert sha == saved["sha256"]
    else:
        sha = saved["sha256"]
    assert sha == read(root / "combined.json")["converted_sha256"][key]
    return dict(
        key=key,
        checkpoint=str(checkpoint),
        network=str(root / (sha + ".bin")),
        sha256=sha,
        source_sha256=digest(source),
        updates=steps,
        reference=saved["history"][-1] if key == "xl" else saved["loss"],
    )


def inputs(root, gen):
    key = {1: "x", 3: "g"}[gen]
    base = read(root / "epochs.json")[key]
    source = read(Path(base["source"]) / "config.json")
    directory = Path("data/nnue-generation-iteration") / f"gen-{gen}" / "teacher"
    files = [
        entry | {"path": str(directory / Path(entry["path"]).name)}
        for entry in source["inputs"]["files"]
    ]
    assert (
        len(files)
        == len({e["path"] for e in files})
        == len({e["sha256"] for e in files})
        == 43 * gen
    )
    return files, source["preprocessing"]


def collect(rows, models, files, expected, gen):
    keys = [m["key"] for m in models]
    header, *data, indexes = rows
    assert header == dict(keys=keys)
    assert [r["sha256"] for r in data] == [f["sha256"] for f in files]
    assert indexes == {
        name: expected[name] for name in ["training_indices_sha256", "validation_indices_sha256"]
    }
    for i, part in enumerate(["training_positions", "validation_positions"]):
        assert sum(r["counts"][i] for r in data) == expected[part]
    for r in data:
        assert len(r["groups"]) == 3
        assert sum(g["count"] for g in r["groups"]) == r["counts"][1]
        for g in r["groups"]:
            assert len(g["squared_error"]) == len(models)
            assert all(
                len(v) == 2 and all(0 <= n <= g["count"] for n in v) for v in g["squared_error"]
            )

    def average(groups):
        count = sum(g["count"] for g in groups)
        return {
            "count": count,
            "mse": {
                key: [math.fsum(g["squared_error"][i][k] for g in groups) / count for k in (0, 1)]
                for i, key in enumerate(keys)
            },
        }

    groups = [average([r["groups"][i] for r in data]) for i in range(3)]
    total = average([g for r in data for g in r["groups"]])
    assert total["count"] == sum(g["count"] for g in groups) == expected["validation_positions"]
    error = {}
    for model in models:
        key = model["key"]
        for idx, v in enumerate(total["mse"][key]):
            assert math.isclose(
                v,
                sum(g["count"] * g["mse"][key][idx] for g in groups) / total["count"],
                abs_tol=1e-15,
            )
        if (key == "g") == (gen == 3):
            error[key] = total["mse"][key][0] - model["reference"]
            assert abs(error[key]) < 1e-8, (key, error[key])
    return dict(
        generation=gen,
        files=len(files),
        total=total,
        groups=groups,
        verification=error,
        checkpoints={m["key"]: m["source_sha256"] for m in models},
        **indexes,
    )


def run(binary, root, out, gen):
    files, expected = inputs(root, gen)
    keys = {1: ["x", "xl", "e2", "y", "e22", "y2", "g"], 3: ["x", "e2", "y", "g"]}[gen]
    models = [prepare(root, out, key) for key in keys]
    spec = out / "schedule.json"
    with spec.open("x") as f:
        json.dump(dict(files=files, models=models), f)
    log = out / "measurements.jsonl"
    with log.open("xb") as f:
        subprocess.run([binary, "validation", spec], check=True, stdout=f)
    result = collect(
        [json.loads(v) for v in log.read_bytes().splitlines()], models, files, expected, gen
    )
    print(json.dumps(result, ensure_ascii=False, allow_nan=False, indent=2, sort_keys=True))


if __name__ == "__main__":
    run(*map(Path, sys.argv[1:4]), int(sys.argv[4]))
