"""Check training duration, schedule, minibatches, initialization and exported weights."""

import json
import runpy
import sys
from hashlib import sha256
from pathlib import Path


def digest(path):
    return sha256(path.read_bytes()).hexdigest()


def read(path):
    return json.loads(path.read_bytes())


def run(out, archive, ages):
    table = read(archive / "weights.json")
    root = Path("data/nnue-epoch-length-analysis-20261124")
    trainer = Path("data/nnue-decay-to-end/minase-trainer-afdc36fb")
    assert digest(trainer) == "6c7b5ce0489cf1d53aa5157e68ce19b748ef6bd398c04b73c6a8e62234ed8c6d"
    [command] = [s for s in (root / "run.sh").read_text().splitlines() if s.startswith("trainer=")]
    assert command.endswith("/" + str(trainer))

    reference = read(Path(table["y"]["source"]) / "config.json")
    network = (archive / (table["g"]["sha256"] + ".bin")).read_bytes()
    assert sha256(network).hexdigest() == table["g"]["sha256"]
    rename = runpy.run_path(str(ages / "ages.py"))["rename"]
    paths = {k: Path(table[k]["source"]) for k in ("x", "y", "g")}
    paths.update(e2=root / "ep2-seed1", e22=root / "ep2-seed2", y2=root / "ep4-seed2")
    result = {}
    initial = {}
    for key, folder in paths.items():
        config = read(folder / "config.json")
        summary = read(folder / "summary.json")
        history = [json.loads(s) for s in (folder / "training.jsonl").read_bytes().splitlines()]
        assert summary["status"] == "candidate"
        assert summary["stopped_by"] == ("validation_patience" if key == "x" else "completed")
        selected = summary["selected_superbatch"]
        assert selected == (4 if key in ("x", "e2", "e22") else 8)
        count = summary["completed_superbatches"]
        assert count == (6 if key == "x" else selected)
        assert [r["superbatch"] for r in history] == list(range(count + 1))
        chosen = history[selected]
        assert chosen["validation_loss"] == summary["selected_validation_loss"]
        settings = config["settings"]
        if key != "g":
            seed = 2 if key in ("e22", "y2") else 1
            for field in ("inputs", "architecture", "preprocessing"):
                assert config[field] == reference[field]
            assert settings["batches_per_superbatch"] == 2890
            assert chosen["total_steps"] == selected * 2890
            assert all(r["steps"] == 2890 for r in history[1:])
            horizon = 390656 / 2890 if key == "x" else float(count)
            planned = 136 if key == "x" else count
            assert config["arguments"]["superbatches"] == planned
            expected = reference["settings"] | {
                "seed": seed,
                "lr_schedule": {"kind": "cosine", "horizon_superbatches": horizon, "floor": 0.027},
            }
            if key == "x":
                expected.update(validation_patience=2, validation_superbatches=1)
                assert chosen["validation_loss"] == min(r["validation_loss"] for r in history)
            assert settings == expected
            exclude = {"seed", "superbatches", "output_dir", "lr_schedule", "validation_patience"}

            def shared(cfg):
                return {k: v for k, v in cfg["arguments"].items() if k not in exclude}

            assert shared(config) == shared(reference)
            probe = [history[0]["validation_loss"], history[0]["statistics"]]
            if seed in initial:
                assert probe == initial[seed]
            else:
                initial[seed] = probe
        raw = folder / "nnue.bin"
        renamed = rename(raw.read_bytes(), network)
        sha = sha256(renamed).hexdigest()
        if key in table:
            known = table[key]
            assert digest(folder / "config.json") == known["config_sha256"]
            assert digest(raw) == known["raw_sha256"] and sha == known["sha256"]
            assert renamed == (archive / (sha + ".bin")).read_bytes()
        else:
            assert renamed[:214] == network[:214]
            with (out / (sha + ".bin")).open("xb") as f:
                f.write(renamed)
        result[key] = {
            "source": str(folder),
            "config_sha256": digest(folder / "config.json"),
            "summary_sha256": digest(folder / "summary.json"),
            "log_sha256": digest(folder / "training.jsonl"),
            "seed": settings["seed"],
            "batches": chosen["total_steps"],
            "schedule": settings["lr_schedule"],
            "lr_last": chosen["lr_multiplier_last"],
            "loss": chosen["validation_loss"],
            "history": [r["validation_loss"] for r in history],
            "quantization": summary["quantization"],
            "raw_sha256": digest(raw),
            "sha256": sha,
        }
    print(json.dumps(result, indent=2, sort_keys=True, allow_nan=False))


if __name__ == "__main__":
    run(*map(Path, sys.argv[1:]))
