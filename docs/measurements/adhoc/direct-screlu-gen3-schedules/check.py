"""Independently check inputs, schedule, snapshot order, selection rules and export."""

import hashlib
import json
import math
import runpy
import subprocess
import sys
from pathlib import Path
from zipfile import ZipFile


def read(path):
    return json.loads(path.read_bytes())


def digest(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def choose(loss):
    # Validation at initialization cannot be used to select a trained model.
    assert len(loss) == 8 and all(math.isfinite(x) and x > 0 for x in loss)
    best = min(range(8), key=loss.__getitem__) + 1
    early = 1
    stop = None
    for k, x in enumerate(loss[1:], 2):
        if x < loss[early - 1]:
            early = k
        elif k == early + 2:
            stop = k
            break
    return {"last": 8, "best": best, "patience": early, "stop": stop}


def check_inputs(policy, original, folder, arm, cfg):
    seed, horizon = policy["runs"][arm]
    old = read(original / "train/config.json")
    args = cfg["arguments"]
    assert cfg["device"] == "cuda" and cfg["resolved_threads"] == policy["threads"]
    assert cfg["resumes"] == []
    expected = dict(old["architecture"])
    assert expected["feature_set"] == "P" and expected["K_t"] == policy["k_t"]
    expected["feature_set"] = "A"
    assert cfg["architecture"] == expected
    names = [str(original / f"teacher/book-{i}.mnsd") for i in range(129)]
    settings = dict(old["arguments"])
    settings.update(
        data=names,
        output_dir=str(folder / arm),
        seed=seed,
        buckets=policy["buckets"],
        bucket_positions=policy["bucket_positions"],
        scratch_dir=str(folder / "scratch"),
        threads=policy["threads"],
        lr_schedule={"kind": "cosine", "horizon_superbatches": horizon / 9565, "floor": 0.027},
    )
    assert args == settings, {
        k
        for k in set(args) | set(settings)
        if k not in args or k not in settings or args[k] != settings[k]
    }
    assert cfg["preprocessing"] == old["preprocessing"]
    files = cfg["inputs"]["files"]
    assert [i["path"] for i in files] == [str(Path(x).resolve()) for x in names]
    hashes = [i["sha256"] for i in files]
    assert hashes == [i["sha256"] for i in old["inputs"]["files"]]
    assert hashlib.sha256(("\n".join(hashes) + "\n").encode()).hexdigest() == policy["inputs"]


def check_log(policy, arm, rows):
    _, horizon = policy["runs"][arm]
    assert len(rows) == 9
    for j, t in enumerate(rows):
        assert t["device"] == "cuda" and t["superbatch"] == j and t["total_steps"] == 9565 * j
        assert t["statistics"]["samples"] == policy["validation"]
        assert math.isclose(t["epochs"], j * 9565 / 19123, rel_tol=1e-12)
        assert math.isfinite(t["validation_loss"]) and t["validation_loss"] > 0
        if j:
            assert math.isfinite(t["train_loss"]) and t["train_loss"] > 0 and t["steps"] == 9565
            for f, u in (("first", 9565 * (j - 1)), ("last", 9565 * j - 1)):
                expected = 0.027 + 0.973 * 0.5 * (1 + math.cos(math.pi * u / horizon))
                assert math.isclose(t["lr_multiplier_" + f], expected, rel_tol=1e-11)
        else:
            assert t["train_loss"] is None
    return choose([t["validation_loss"] for t in rows[1:]])


def weight_sum(path):
    with ZipFile(path) as f:
        hashes = {
            n: hashlib.sha256(f.read(n)).hexdigest()
            for n in f.namelist()
            if n.startswith("weights.")
        }
    assert len(hashes) > 0
    return hashlib.sha256(json.dumps(hashes, sort_keys=True).encode()).hexdigest()


def summarize(folder, arm, policy, original, dest):
    path = folder / arm
    data = folder / (arm + "-checkpoints")
    config = read(path / "config.json")
    check_inputs(policy, original, folder, arm, config)
    train = runpy.run_path(str(Path(__file__).with_name("train.py")))
    assert read(data / "command.json") == train["command"](folder, original, policy, arm)
    records = [json.loads(t) for t in (path / "training.jsonl").read_bytes().splitlines()]
    selection = check_log(policy, arm, records)
    summary = read(path / "summary.json")
    assert summary["status"] == "candidate" and summary["stopped_by"] == "completed"
    assert summary["planned_steps"] == summary["completed_steps"] == 76520
    assert summary["completed_superbatches"] == summary["selected_superbatch"] == 8
    losses = [t["validation_loss"] for t in records]
    assert summary["selected_validation_loss"] == summary["final_validation_loss"] == losses[-1]
    assert summary["quantization"]["samples"] == summary["removal_sign"]["positions"] == 10000
    seed, h = policy["runs"][arm]
    out = dest / arm
    out.mkdir()
    outputs = {}
    for j in range(9):
        f = data / f"{j}.npz"
        state = train["progress"](f)
        assert state["completed_steps"] == j * 9565 and state["completed_superbatches"] == j
        assert state["config"]["settings"] == config["settings"]
        if j in (0, 4, 8, selection["best"], selection["patience"]):
            target = out / f"{j}.bin"
            subprocess.run([folder / "export", f, str(seed), str(j), target], check=True)
            outputs[str(j)] = digest(target)
    assert outputs["8"] == digest(path / "nnue.bin")
    assert weight_sum(data / "8.npz") == weight_sum(path / "latest.npz")
    stats = [
        list(map(int, r.split()[1:]))
        for r in (data / "resources.tsv").read_text().splitlines()[1:]
    ]
    peak = max(r[0] for r in stats)
    assert 0 < peak <= policy["scratch_upper_bytes"]
    result = {
        "seed": seed,
        "horizon": h,
        "losses": losses,
        "selection": selection,
        "initial": weight_sum(data / "0.npz"),
        "networks": outputs,
        "ratio": losses[-1] / min(losses[1:]),
        "scratch_peak": peak,
        "min_free": min(r[1] for r in stats),
        "gpu_peak": max(t["gpu_memory_used_bytes"] for t in records),
        "diagnostics": summary,
    }
    with (out / "report.json").open("x") as f:
        json.dump(result, f, ensure_ascii=False, allow_nan=False, indent=2)
    print(arm, selection, result["ratio"], outputs["8"], peak)


if __name__ == "__main__":
    assert __debug__ and len(sys.argv) == 4
    base = Path(sys.argv[1]).resolve()
    original = Path("data/nnue-generation-iteration/gen-3").resolve()
    policy = read(Path(__file__).with_name("policy.json"))
    assert digest(original / "train/config.json") == policy["original_config"]
    summarize(base, sys.argv[2], policy, original, Path(sys.argv[3]))
