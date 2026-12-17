"""Compare C, U and G against two fixed opponents on matched openings."""
from hashlib import sha256
import json
from math import sqrt
from pathlib import Path
import runpy
from statistics import mean, stdev, NormalDist
import sys

HERE = Path(__file__).resolve().parent
ROOT = Path("data/matches")


def read(path):
    return json.loads(path.read_bytes())


P = read(HERE / "policy.json")


def check(settings, tag, validation, jobs):
    folder = ROOT / settings["folders"][tag]
    game = read(folder / "manifest.json")
    [call] = read(folder / "invocations.json")
    assert call["runner"] == dict(version=P["runner"], sha256=P["runner_sha256"])
    assert call["target_pairs"] == P["openings"] == 200 and game["mode"] == dict(kind="elo")
    assert game["seed"] == P["seed" if validation else "reference"]
    assert game["rules_source"] == "lishogi" and not game["ponder"] and game["max_ply"] == 4096
    assert game["canonical_rules"] == ["L1", "L2", "P0", "P3", "R1", "E1", "E3"]
    if tag in P["new_runs"]:
        assert game["concurrency"] == jobs[tag][0]
    for role, label in zip(["candidate", "baseline"], settings["labels"][tag], strict=True):
        agent = game[role]
        assert game["engine_threads"][role] == 1 and game["hash_mb"][role] == 256
        assert agent["limit"] == dict(kind="fixed", nodes=20000, depth=None)
        [(name, path)] = agent["options"]
        assert name == "EvalFile" and Path(path).name == P["converted_sha256"][label] + ".bin"
        assert agent["network_sha256"] == P["converted_sha256"][label]
        exe = agent["identity"]
        assert Path(exe.pop("working_directory")).is_absolute()
        if role == "candidate" and validation:
            assert Path(exe.pop("program")).name == "tuner"
            assert exe == dict(kind="command", args=["--protocol", "usi"], protocol="usi")
        else:
            assert exe == dict(kind="commit", args=[], hash=P["commit"], sha256=P["binary"])


def independent(archive):
    def keys(settings):
        folder = ROOT / settings["folders"][settings["existing"]] / "pairs"
        pairs, openings, prefixes = set(), set(), set()
        for n in range(1, 201):
            p = read(folder / f"{n:020d}.json")
            pairs.add(p["pair_seed"])
            openings.add(p["opening"]["seed"])
            prefixes.add(tuple(p["opening"]["moves"]))
        assert len(pairs) == len(openings) == len(prefixes) == 200
        return pairs, openings, prefixes

    for left, right in zip(keys(archive), keys(P), strict=True):
        assert not left & right


def endpoints(values):
    return mean(values), stdev(values) / sqrt(len(values))


def summarize(records, labels):
    # Even the six point estimates and single-opponent contrasts use the same openings.
    complete = [i for i in range(200) if all(d["scores"][i] is not None for d in records.values())]
    lo, hi = {}, {}
    for tag, data in records.items():
        a, b = labels[tag]
        if b in ("j", "v"):
            lo[a + b], hi[a + b] = data["lower"], data["upper"]
        else:
            assert b == "g" and a in ("j", "v")
            lo[b + a] = [1 - z for z in data["upper"]]
            hi[b + a] = [1 - z for z in data["lower"]]
    assert set(lo) == set(hi) == {"cj", "cv", "uj", "uv", "gj", "gv"}
    out = {}
    for opponents in ("j", "v", "jv"):
        def estimate(c, u, g):
            weights = {x + y: w / len(opponents)
                       for x, w in zip("cug", (c, u, g), strict=True) for y in opponents}

            def bound(minimize):
                return [sum(w * (lo if (w >= 0) == minimize else hi)[k][i]
                            for k, w in weights.items()) for i in range(200)]

            a, b = bound(True), bound(False)
            assert all(a[i] <= b[i] for i in range(200))
            assert all(a[i] == b[i] for i in complete)
            x, se = endpoints([a[i] for i in complete])
            report = dict(mean=x, ci=[x - 1.96 * se, x + 1.96 * se], bounds=[mean(a), mean(b)])
            if opponents == "jv" and (c, u, g) in ((1, 0, -1), (1, -2, 1)):
                z = NormalDist().inv_cdf(1 - 0.05 / 4)
                report["band"] = [mean(a) - z * endpoints(a)[1], mean(b) + z * endpoints(b)[1]]
            return report

        out[opponents] = dict(c=estimate(1, 0, 0), u=estimate(0, 1, 0), g=estimate(0, 0, 1),
                              h=estimate(1, -1, 0), r=estimate(0, 1, -1),
                              plus=estimate(1, 0, -1), minus=estimate(1, -2, 1))
        for i in complete:
            c, u, g = [mean(lo[x+y][i] for y in opponents) for x in "cug"]
            assert (c - u) + (u - g) == c - g and (c - u) - (u - g) == c - 2*u + g
    return dict(n=len(complete), excluded=[i+1 for i in range(200) if i not in complete], data=out)


def main(base, archive, mp, qr, tuner, work, mode):
    measurement = runpy.run_path(str(mp / "decompose.py"))
    result = runpy.run_path(str(qr / "analyze.py"))["result"]
    settings = measurement["SET"]
    groups, defaults = settings["settings"](base)
    assert settings["declared"](tuner) == defaults and not settings["options"](groups, 0)
    assert sha256(tuner.read_bytes()).hexdigest() == P["tuning"]
    assert P["seed"] != P["reference"] and __debug__
    old = read(archive / "combined.json")
    if mode == "archive":
        plan, tags = old, P["discovery"]
    else:
        plan = P
        if mode == "repeat":
            independent(old)
            tags = P["reused"] + P["new_runs"]
        else:
            assert mode in P["new_runs"]
            tags = [mode]
    jobs = read(work / "allocation.json")["jobs"]
    results = {}
    for k in tags:
        check(plan, k, mode != "archive", jobs)
        results[k] = measurement["measure"](plan, k, result)
    if len(tags) == 1:
        with (work / mode / "checked.json").open("x") as f:
            json.dump(results[mode], f, allow_nan=False)
        return
    print(json.dumps(summarize(results, plan["labels"]), indent=2, allow_nan=False))


if __name__ == "__main__":
    main(*map(Path, sys.argv[1:-1]), sys.argv[-1])
