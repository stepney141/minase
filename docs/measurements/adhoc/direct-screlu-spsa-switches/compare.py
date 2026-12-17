"""Compare reverting two sets of SPSA updates with the same opponent and openings."""

import json
import runpy
import sys
from hashlib import sha256
from pathlib import Path
from statistics import NormalDist

HERE = Path(__file__).resolve().parent


def read(path):
    return json.loads(path.read_bytes())


def switches(base, prior, plan):
    setup = runpy.run_path(str(prior / "settings.py"))
    groups, defaults = setup["settings"](base)
    both = setup["options"](groups, 15)
    selected = plan["unanimous"]
    choices = {
        "0": [],
        "15": both,
        "21": [pair for pair in both if pair[0].removeprefix("Tune_") in selected],
        "62": [pair for pair in both if pair[0].removeprefix("Tune_") not in selected],
    }
    assert len(choices["21"]) == 21 and len(choices["62"]) == 62
    return choices, defaults


def provenance(base, prior, records, plan):
    api = runpy.run_path(str(base / "direct-screlu-spsa-halves/halves.py"))
    table = api["analyze"](records / "nnue-gen3-search-retune")["replay"]["parameters"]
    changed = {k: v for k, v in list(table.items())[:85] if v["change"]}
    choices, defaults = switches(base, prior, plan)
    assert set(changed) == {k.removeprefix("Tune_") for k, _ in choices["15"]}
    assert plan["unanimous"] == [k for k, row in changed.items() if row["same"] == 70]
    for name, old in choices["15"]:
        key = name.removeprefix("Tune_")
        assert defaults[key][0] - int(old) == changed[key]["change"]
    print(json.dumps(choices))


def summarize(p, records, compare):
    columns = {p["labels"][k][0] + str(p["mask"][k]): k for k in records}
    assert len(records) == 8 and set(columns) == {
        n + b for n in "cg" for b in ("0", "15", "21", "62")
    }
    data = [records[k] for k in columns.values()]
    z = NormalDist().inv_cdf(1 - 0.05 / 14)

    def contrast(plus, minus="", scale=1, *, primary=False):
        pos, neg = set(plus.split()), set(minus.split())
        assert pos.isdisjoint(neg) and pos | neg <= columns.keys()
        weights = [(int(c in pos) - int(c in neg)) * scale for c in columns]
        return compare(data, weights, z if primary else None)

    levels = {k: contrast(c) for c, k in columns.items()}
    questions = {
        "c21": ("c21", "c15"),
        "c62": ("c62", "c15"),
        "g21": ("g21", "g0"),
        "g62": ("g62", "g0"),
        "c": ("c21", "c62"),
        "g": ("g21", "g62"),
        "difference": ("c21 g62", "c62 g21"),
    }
    primary = {key: contrast(*pair, primary=True) for key, pair in questions.items()}
    contributions = {}
    for n in "cg":
        a = contrast(f"{n}21 {n}15", f"{n}0 {n}62", 0.5)
        b = contrast(f"{n}62 {n}15", f"{n}0 {n}21", 0.5)
        assert abs(a["mean"] + b["mean"] - contrast(n + "15", n + "0")["mean"]) < 1e-12
        assert abs(a["mean"] - b["mean"] - primary[n]["mean"]) < 1e-12
        contributions[n + "21"], contributions[n + "62"] = a, b
    return {"levels": levels, "primary": primary, "contributions": contributions}


def main(base, prior, ordering, tuner, work, requested):
    ref = runpy.run_path(str(prior / "decompose.py"))
    api = runpy.run_path(str(ordering))
    p = read(HERE / "policy.json")
    previous = read(prior / "policy.json")
    known = read(base / "direct-screlu-archived-recipes/combined.json")
    for k in (
        "seed",
        "openings",
        "rules",
        "threads",
        "runner",
        "runner_sha256",
        "tuning",
        "binary",
        "nodes",
        "hash_mb",
        "commit",
        "existing",
    ):
        assert p[k] == previous[k]
    assert len(p["reference"]) == 4 and len(p["new_runs"]) == 4
    for k in p["reference"]:
        for field in ("labels", "folders", "mask"):
            assert p[field][k] == previous[field][k]
    for k, v in p["converted_sha256"].items():
        assert known["converted_sha256"][k] == v
    choices, defaults = switches(base, prior, p)
    assert sha256(tuner.read_bytes()).hexdigest() == p["tuning"]
    assert ref["SET"]["declared"](tuner) == defaults
    old = read(prior / "allocation.json")["jobs"]
    new = read(work / "allocation.json")["jobs"]
    assert not old.keys() & new.keys() and set(new) <= set(p["new_runs"])
    jobs = old | new

    def config(tag):
        mask = p["mask"][tag]
        switch = choices[str(mask)]
        return ref["check"](Path("data/matches", p["folders"][tag]), jobs, p, tag, switch, tuner)

    normal = config(p["existing"])
    keys = p["reference"] + p["new_runs"]
    if requested:
        for k in requested:
            assert k in keys and config(k) == normal
            stats = ref["measure"](p, k, api["result"])
            with (work / k / "checked.json").open("x") as f:
                json.dump(stats, f, allow_nan=False, indent=2)
            print(k, stats["wdl"], stats["rate"])
    else:
        assert set(new) == set(p["new_runs"])
        records = {k: read(work / k / "checked.json") for k in keys}
        print(json.dumps(summarize(p, records, api["compare"]), allow_nan=False, indent=2))


if __name__ == "__main__":
    assert __debug__
    if sys.argv[1] == "provenance":
        provenance(*map(Path, sys.argv[2:]), read(HERE / "policy.json"))
    else:
        main(*map(Path, sys.argv[1:6]), sys.argv[6:])
