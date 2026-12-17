"""Measure transfer from the two networks used in the original SPSA sessions."""

import json
import runpy
import subprocess
import sys
from hashlib import sha256
from pathlib import Path
from statistics import NormalDist

HERE = Path(__file__).resolve().parent


def read(path):
    return json.loads(path.read_bytes())


def provenance(base, archive, old, plan):
    versions = plan["versions"]
    converter = runpy.run_path(
        str(
            base.parent
            / "direct-screlu-evaluation/direct-screlu-evaluation-compatibility/convert.py"
        )
    )

    def git(commit, path):
        return subprocess.check_output(["git", "show", f"{commit}:crates/minase/{path}"])

    def network(k):
        raw = git(versions[k], "nets/nnue.bin")
        data = converter["convert"](raw)
        expected = plan["converted_sha256"][k]
        assert sha256(data).hexdigest() == expected
        assert (archive / (expected + ".bin")).read_bytes() == data
        return raw

    v = network("v")
    assert sha256(v).hexdigest() == converter["SOURCES"][versions["v"]]
    assert git(versions["session_v"], "nets/nnue.bin") == v
    assert git(versions["coefficients_v"], "nets/nnue.bin") == v
    assert network("c") != v
    params = "src/search/alphabeta/params.rs"
    raw = git(versions["v"], params)
    assert raw == git(versions["coefficients_v"], params)

    # The source tree moved and one doc link changed. Compare all non-comment lines.
    def lines(data):
        return [s for s in data.splitlines() if not s.lstrip().startswith(b"//")]

    assert lines(raw) == lines(git(versions["c"], "src/search/params.rs"))
    gen3 = plan["converted_sha256"]["g"]
    saved = (archive / (gen3 + ".bin")).read_bytes()
    assert sha256(saved).hexdigest() == gen3
    before = old.read_bytes()
    assert (
        sha256(before).hexdigest()
        == "cbbccf6f5ee7097fd890086d2cf4bca72ed969da28353cb0c4a2f4d781acc244"
    )
    restore = runpy.run_path(str(base / "direct-screlu-generation-matches/ages.py"))["rename"]
    assert restore(before, saved) == saved
    print("V C G verified")


def summarize(p, records, compare):
    nets = ("v", "g", "c")
    tags = {(p["labels"][k][0], p["mask"][k]): k for k in records}
    columns = [(n, m) for n in nets for m in (0, 15)]
    assert len(records) == 6 and set(tags) == set(columns)
    data = [records[tags[k]] for k in columns]
    z = NormalDist().inv_cdf(1 - 0.05 / 6)

    def difference(positive, negative, primary=False):
        assert set(positive).isdisjoint(negative)
        terms = [int(x in positive) - int(x in negative) for x in columns]
        assert sum(abs(v) for v in terms) == len(positive) + len(negative)
        return compare(data, terms, z if primary else None)

    scores = {tags[c]: difference([c], []) for c in columns}
    changes = {k: difference([(k, 15)], [(k, 0)], k == "v") for k in nets}
    versus = {}
    for a, b in [("v", "g"), ("c", "v"), ("c", "g")]:
        interaction = difference([(a, 15), (b, 0)], [(a, 0), (b, 15)], "v" in (a, b))
        assert abs(interaction["mean"] - changes[a]["mean"] + changes[b]["mean"]) < 1e-12
        levels = [difference([(a, m)], [(b, m)]) for m in (0, 15)]
        assert abs(interaction["mean"] - levels[1]["mean"] + levels[0]["mean"]) < 1e-12
        versus[a + "-" + b] = {
            "default": levels[0],
            "switched": levels[1],
            "interaction": interaction,
        }
    return {
        "scores": scores,
        "changes": changes,
        "versus": versus,
        "c15_g0": difference([("c", 15)], [("g", 0)]),
        "v15_g0": difference([("v", 15)], [("g", 0)]),
    }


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
    assert len(p["reference"]) == 4 and len(p["new_runs"]) == 2
    for k in p["reference"]:
        for field in ("labels", "folders", "mask"):
            assert p[field][k] == previous[field][k]
    for k, v in p["converted_sha256"].items():
        assert known["converted_sha256"][k] == v
    groups, defaults = ref["SET"]["settings"](base)
    assert sha256(tuner.read_bytes()).hexdigest() == p["tuning"]
    assert ref["SET"]["declared"](tuner) == defaults
    old = read(prior / "allocation.json")["jobs"]
    new = read(work / "allocation.json")["jobs"]
    assert not old.keys() & new.keys() and set(new) <= set(p["new_runs"])
    jobs = old | new

    def config(tag):
        mask = p["mask"][tag]
        switches = ref["SET"]["options"](groups, mask)
        assert mask in (0, 15) and len(switches) == (83 if mask else 0)
        return ref["check"](Path("data/matches", p["folders"][tag]), jobs, p, tag, switches, tuner)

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
