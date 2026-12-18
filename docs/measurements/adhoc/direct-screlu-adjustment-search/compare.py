"""Compare the same two sets of search coefficients before and after adjusting weights."""

import json
import runpy
import sys
from hashlib import sha256
from pathlib import Path
from statistics import NormalDist

HERE = Path(__file__).resolve().parent


def read(path):
    return json.loads(path.read_bytes())


def summarize(p, records, compare):
    tags = {(p["labels"][k][0], p["mask"][k]): k for k in records}
    nets = ("u", "c", "uf", "g", "gf")
    cols = [(net, m) for net in nets for m in (0, 15)]
    assert len(records) == len(tags) == len(cols) and set(tags) == set(cols)
    rows = [records[tags[c]] for c in cols]
    z = NormalDist().inv_cdf(1 - 0.05 / 6)

    def difference(positive, negative, primary=False):
        assert set(positive).isdisjoint(negative)
        terms = [int(c in positive) - int(c in negative) for c in cols]
        assert sum(abs(v) for v in terms) == len(positive) + len(negative)
        return compare(rows, terms, z if primary else None)

    scores = {tags[c]: difference([c], []) for c in cols}
    changes = {k: difference([(k, 15)], [(k, 0)]) for k in nets}
    versus = {}
    for a, b in [("c", "u"), ("uf", "u"), ("gf", "g"), ("uf", "c"), ("gf", "c")]:
        sides = [difference([(a, m)], [(b, m)]) for m in (0, 15)]
        change = difference([(a, 15), (b, 0)], [(a, 0), (b, 15)], b != "c")
        assert abs(change["mean"] - changes[a]["mean"] + changes[b]["mean"]) < 1e-12
        assert abs(change["mean"] - sides[1]["mean"] + sides[0]["mean"]) < 1e-12
        versus[a + "-" + b] = dict(default=sides[0], switched=sides[1], interaction=change)
    return dict(scores=scores, changes=changes, versus=versus)


def main(base, prior, ordering, tuner, work, requested):
    ref = runpy.run_path(str(prior / "decompose.py"))
    api = runpy.run_path(str(ordering))
    p = read(HERE / "policy.json")
    previous = read(prior / "policy.json")
    fixed = read(base / "direct-screlu-fixed-psqt" / "combined.json")
    for k in (
        "seed",
        "runner_sha256",
        "tuning",
        "binary",
        "nodes",
        "hash_mb",
        "commit",
        "existing",
    ):
        assert p[k] == previous[k]
    for tag in p["reference"]:
        for field in ("labels", "folders", "mask"):
            assert p[field][tag] == previous[field][tag]
    for k, h in p["converted_sha256"].items():
        assert h == fixed["converted_sha256"][k]
    groups, defaults = ref["SET"]["settings"](base)
    assert sha256(tuner.read_bytes()).hexdigest() == p["tuning"]
    assert ref["SET"]["declared"](tuner) == defaults
    old = read(prior / "allocation.json")["jobs"]
    extra = read(work / "allocation.json")["jobs"]
    assert set(extra) <= set(p["new_runs"]) and not old.keys() & extra.keys()
    assert len(p["reference"]) == 4 and len(p["new_runs"]) == 6
    jobs = old | extra

    def config(tag):
        mask = p["mask"][tag]
        switches = ref["SET"]["options"](groups, mask)
        assert mask in (0, 15) and len(switches) == (83 if mask else 0)
        return ref["check"](Path("data/matches", p["folders"][tag]), jobs, p, tag, switches, tuner)

    normal = config(p["existing"])
    keys = p["reference"] + p["new_runs"]
    if requested:
        for tag in requested:
            assert tag in keys and config(tag) == normal
            stats = ref["measure"](p, tag, api["result"])
            with (work / tag / "checked.json").open("x") as f:
                json.dump(stats, f, allow_nan=False, indent=2)
            print(tag, stats["wdl"], stats["rate"])
    else:
        assert set(extra) == set(p["new_runs"])
        records = {k: read(work / k / "checked.json") for k in keys}
        print(json.dumps(summarize(p, records, api["compare"]), allow_nan=False, indent=2))


if __name__ == "__main__":
    assert __debug__
    main(*map(Path, sys.argv[1:6]), sys.argv[6:])
