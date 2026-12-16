"""Check archived teacher configurations and compare scores on matched openings."""

import json
from pathlib import Path
import runpy
import sys


def read(p):
    return json.loads(p.read_bytes())


def configurations(plan):
    facts = {}
    books = {}
    settings = {}
    subsets = {}
    for key, src in plan["sources"].items():
        folder = Path("data", src)
        conf = read(folder / "config.json")
        done = read(folder / "summary.json")
        files = conf["inputs"]["files"]
        books[key] = {Path(q["path"]).stem: q["sha256"] for q in files}
        assert len(files) == len(books[key])
        st = settings[key] = conf["settings"]
        prep = subsets[key] = conf["preprocessing"]
        assert st["batch"] == 16384 and st["lambda"] == 1
        assert st["lr_schedule"] == dict(kind="cosine", floor=0.027, horizon_superbatches=8)
        assert st["batches_per_superbatch"] * 8 == done["completed_steps"]
        assert done["completed_superbatches"] == done["selected_superbatch"] == 8
        a = st["architecture"]
        assert a["kind"] == "LayerStack" and a["H"] == 256
        facts[key] = dict(
            files=len(files),
            train=prep["training_positions"],
            valid=prep["validation_positions"],
            seed=st["seed"],
            steps=done["completed_steps"],
            epochs=done["epochs"],
            scale=st["teacher_cp_per_logit"],
            divisor=a["m"],
            rules=conf["arguments"]["rules"],
        )
    assert books["y"] == books["y2"] and subsets["y"] == subsets["y2"]
    assert settings["y"] | {"seed": 2} == settings["y2"]
    assert books["qa"] == {f"book-{i}": books["g"][f"book-{i}"] for i in range(0, 129, 3)}
    assert len(books["qa"]) == len(books["y"]) == 43
    assert not (set(books["qa"].values()) & set(books["y"].values()))
    a = settings["y"]["architecture"]
    assert a["feature_set"] == "P" and "loss" not in a
    assert a | {"feature_set": "A", "loss": "mse"} == settings["qa"]["architecture"]
    assert settings["qa"]["loss"] == "mse"
    return facts


def contrast(plan, utility):
    tests = plan["contrasts"]
    keys = list(dict.fromkeys(k for test in tests.values() for k in test))
    runs = dict(tags=plan["folders"], order=keys)
    rows = list(utility["records"](runs))
    report = {}
    for name, weights in tests.items():
        ids = [keys.index(k) for k in weights]
        data = [(n, [values[j] for j in ids]) for n, values in rows]
        report[name] = utility["analyze"](data, list(weights.values()), len(tests))
    return report


def main():
    here = Path(__file__).resolve().parent
    plan = read(here / "combined.json")
    result = {"training": configurations(plan)}
    if len(sys.argv) == 2:
        result["scores"] = contrast(plan, runpy.run_path(sys.argv[1]))
    elif len(sys.argv) != 1:
        raise SystemExit("usage: compare.py [path/to/contrasts.py]")
    print(json.dumps(result, indent=2, allow_nan=False))


if __name__ == "__main__":
    main()
