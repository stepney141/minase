"""Retain the inspected checkpoints and the matched control in a portable report."""

import json
import math
import runpy
import sys
from pathlib import Path


def read(p):
    return json.loads(p.read_bytes())


def equal(a, b):
    if isinstance(a, dict):
        return a.keys() == b.keys() and all(equal(v, b[k]) for k, v in a.items())
    if isinstance(a, list):
        return len(a) == len(b) and all(equal(x, y) for x, y in zip(a, b, strict=True))
    return math.isclose(a, b, rel_tol=1e-10, abs_tol=1e-10)


def training(path):
    summary = read(path / "summary.json")
    rows = [json.loads(r) for r in (path / "training.jsonl").read_bytes().splitlines()]
    assert summary["selected_superbatch"] == 8 and summary["status"] == "candidate"
    assert len(rows) == 9 and all(r["total_steps"] == j * 9565 for j, r in enumerate(rows))
    assert all(r["statistics"]["samples"] == 16589226 for r in rows)
    assert rows[-1]["validation_loss"] == summary["selected_validation_loss"]
    config = read(path / "config.json")
    return {
        "device": config["device_name"],
        "preprocessing_seconds": config["preprocessing_seconds"],
        "rows": [
            {k: v for k, v in r.items() if k not in ("device", "gpu_memory_total_bytes")}
            for r in rows
        ],
        "summary": summary,
    }


def collect(folder, source):
    p = read(source / "policy.json")
    runs = {}
    original = Path("data/nnue-generation-iteration/gen-3")
    g = training(original / "train")
    check = runpy.run_path(str(source / "check.py"))
    diag = runpy.run_path(str(source / "diagnose.py"))
    fixed = read(source / "contrasts.json")["fixed"]["g"]
    control = diag["metrics"](folder / "diagnostics/G", fixed)
    diag["validate_bench"](folder / "diagnostics/G/bench.txt", fixed)
    axes = read(folder / "positions/G.json")
    g.update(sha256=fixed, diagnostics=control, approach={k: row["G"] for k, row in axes.items()})
    reference = read(original / "train/config.json")["preprocessing"]
    assert reference["training_positions"] == p["training"]
    assert reference["validation_positions"] == p["validation"]
    for name, (seed, horizon) in p["runs"].items():
        track = training(folder / name)
        report = read(folder / "verified" / name / "report.json")
        check["check_inputs"](
            p, original.resolve(), folder, name, read(folder / name / "config.json")
        )
        rows = track["rows"]
        assert report["diagnostics"] == track["summary"]
        assert report["losses"] == [x["validation_loss"] for x in rows]
        if seed == 1:
            assert rows[0]["validation_loss"] == g["rows"][0]["validation_loss"]
            assert rows[0]["statistics"] == g["rows"][0]["statistics"]
        track.update(
            seed=seed,
            horizon=horizon,
            initial=report["initial"],
            selection=report["selection"],
            ratio=report["ratio"],
            scratch_peak=report["scratch_peak"],
            min_free=report["min_free"],
            checkpoints={},
        )
        checks = folder / "diagnostics" / name
        table = read(checks / "checks.json")
        positions = read(folder / "positions" / (name + ".json"))
        assert all(equal(positions[k]["G"], v["G"]) for k, v in axes.items())
        for i, item in table.items():
            net = item["sha"]
            assert net == report["networks"][i]
            assert check["digest"](folder / "verified" / name / (i + ".bin")) == net
            assert item["eligible"] == (item["ratio"] <= 1.02)
            if item["eligible"]:
                path = checks / i
                m = diag["metrics"](path, net)
                assert m == read(path / "metrics.json")
                diag["validate_bench"](path / "bench.txt", net)
                item["metrics"] = m
                item["approach"] = {k: v[name + "-" + i] for k, v in positions.items()}
                assert item["approach"]["all"]["n"] == 12127
            track["checkpoints"][i] = item
        runs[name] = track
    for seed in ("1", "2"):
        a, b = (runs[k + seed] for k in ("fast", "slow"))
        assert a["initial"] == b["initial"]
        assert a["rows"][0]["statistics"] == b["rows"][0]["statistics"]
    assert runs["fast1"]["initial"] != runs["fast2"]["initial"]
    return {"original": g, "runs": runs}


if __name__ == "__main__":
    assert __debug__ and len(sys.argv) == 2
    root = Path(sys.argv[1]).resolve()
    result = collect(root, Path(__file__).parent.resolve())
    print(json.dumps(result, ensure_ascii=False, allow_nan=False, indent=2))
