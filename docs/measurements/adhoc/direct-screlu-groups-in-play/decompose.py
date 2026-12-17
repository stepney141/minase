"""Estimate order-averaged score changes within each network against a common opponent."""

import json
import runpy
import sys
from collections import Counter
from fractions import Fraction
from hashlib import sha256
from itertools import permutations
from pathlib import Path
from statistics import NormalDist, mean

HERE = Path(__file__).resolve().parent
SET = runpy.run_path(str(HERE / "settings.py"))


def read(path):
    return json.loads(path.read_bytes())


def check(run, config, p, k, opt, tuner):
    m = read(run / "manifest.json")
    [call] = read(run / "invocations.json")
    assert call["runner"] == {"version": p["runner"], "sha256": p["runner_sha256"]}
    assert call["target_pairs"] == p["openings"] == 200
    assert m["mode"] == {"kind": "elo"} and m.pop("concurrency") == config[k][0]
    assert m["rules_source"] == p["rules"] == "lishogi" and not m["ponder"]
    assert m["canonical_rules"] == ["L1", "L2", "P0", "P3", "R1", "E1", "E3"]
    assert m["seed"] == p["seed"] and m["max_ply"] == p["max_ply"] == 4096
    for role, key in zip(("candidate", "baseline"), p["labels"][k], strict=True):
        assert m["engine_threads"][role] == p["threads"] == 1
        assert m["hash_mb"][role] == p["hash_mb"] == 256
        eng = m[role]
        assert eng["limit"] == {"kind": "fixed", "nodes": p["nodes"], "depth": None}
        net = p["converted_sha256"][key]
        assert eng.pop("network_sha256") == net
        (ev, path), *other = eng.pop("options")
        assert ev == "EvalFile" and Path(path).name == net + ".bin"
        ident = eng.pop("identity")
        assert Path(ident.pop("working_directory")).is_absolute()
        if role == "candidate":
            assert other == opt and Path(ident.pop("program")).name == tuner.name
            assert ident == {"kind": "command", "args": ["--protocol", "usi"], "protocol": "usi"}
        else:
            assert key == "j" and not other
            assert ident == {
                "kind": "commit",
                "hash": p["commit"],
                "sha256": p["binary"],
                "args": [],
            }
    return m


def measure(p, k, result):
    old, cur = [Path("data/matches", p["folders"][a], "pairs") for a in (p["existing"], k)]
    score, lo, hi = [], [], []
    wdl = Counter()
    depth = [Counter(), Counter()]
    ends = Counter()
    for i in range(1, p["openings"] + 1):
        pair, ref = [read(f / f"{i:020d}.json") for f in (cur, old)]
        assert pair["pair_number"] == ref["pair_number"] == i
        assert all(pair[m] == ref[m] for m in ("pair_seed", "opening"))
        pts = []
        for g, r, color in zip(pair["games"], ref["games"], ("black", "white"), strict=True):
            assert g["candidate_color"] == r["candidate_color"] == color
            assert all(g[t] == r[t] for t in ("candidate_seed", "baseline_seed"))
            for t in g["turns"]:
                a = depth[int(t["side"] != color)]
                a["moves"] += 1
                if t["stop_reason"] == "depth":
                    assert t["evaluation"]["depth"] == 256 and t["evaluation"]["bound"] == "exact"
                    assert t["completed_time_ms"] is not None
                    a["depth_cap"] += 1
                else:
                    assert t["stop_reason"] == "nodes"
                if t["evaluation"] is None:
                    assert t["completed_time_ms"] is None
                    a["no_depth"] += 1
                else:
                    a["sum_depth"] += t["evaluation"]["depth"]
            ends[g["termination"]["kind"]] += 1
            pts.append(result(g))
        n = pts.count(None)
        total = sum(v for v in pts if v is not None)
        assert pair["category"] == (None if n else total * 2)
        if not n:
            wdl.update(pts)
        score.append(None if n else total / 2)
        lo.append(total / 2)
        hi.append((total + n) / 2)
    return {
        "scores": score,
        "lower": lo,
        "upper": hi,
        "rate": mean(s for s in score if s is not None),
        "wdl": [wdl[t] for t in (1, 0.5, 0)],
        "endings": ends,
        "effort": depth,
    }


def coefficients():
    # Columns are masks 0..15. Each permutation adds each group exactly once.
    rows = [[Fraction(0)] * 16 for _ in range(4)]
    for order in permutations(range(4)):
        m = 0
        for j in order:
            nxt = m | (1 << j)
            rows[j][m] -= Fraction(1, 24)
            rows[j][nxt] += Fraction(1, 24)
            m = nxt
    total = [-1] + [0] * 14 + [1]
    assert [sum(col) for col in zip(*rows, strict=True)] == total
    for j, row in enumerate(rows):
        assert sum(v for v in row if v > 0) == 1 and sum(row) == 0
        for mask in range(16):
            if mask & (1 << j):
                assert row[mask] == -row[mask ^ (1 << j)] > 0
    return [total] + [[float(t) for t in row] for row in rows]


def summary(p, data, compare):
    tags = {(p["labels"][k][0], p["mask"][k]): k for k in p["new_runs"]}
    assert len(tags) == len(p["new_runs"]) == 32
    ordered = [tags[(color, i)] for color in ("c", "g") for i in range(16)]
    full = [data[k] for k in ordered]
    z = NormalDist().inv_cdf(1 - 0.05 / (2 * 15))
    labels = ["total", "lmr", "pruning", "history", "quiescence"]
    result = {}
    for key, factors in (("c", (1, 0)), ("g", (0, 1)), ("c-g", (1, -1))):
        rows = {}
        for name, weights in zip(labels, coefficients(), strict=True):
            v = [t * w for t in factors for w in weights]
            # Even zero coefficients share the complete-pair restriction.
            rows[name] = compare(full, v, z)
        assert abs(rows["total"]["mean"] - sum(rows[j]["mean"] for j in labels[1:])) < 1e-12
        result[key] = rows
    desc = {k: compare(full, [int(k == a) for a in ordered], None) for k in ordered}
    assert len({r["n"] for group in [*result.values(), desc] for r in group.values()}) == 1
    for k in labels:
        c, g, x = (result[tag][k]["mean"] for tag in ("c", "g", "c-g"))
        assert abs(c - g - x) < 1e-12
    return {"effects": result, "descriptive": desc}


def main(base, qr, work, tuner, tags):
    api = runpy.run_path(str(qr))
    p = read(HERE / "policy.json")
    alloc = read(work / "allocation.json")["jobs"]
    groups, defaults = SET["settings"](base)
    assert SET["declared"](tuner) == defaults
    assert sha256(tuner.read_bytes()).hexdigest() == p["tuning"]
    assert p["nodes"] == 20000

    def conf(k):
        opt = SET["options"](groups, p["mask"][k])
        return check(Path("data/matches", p["folders"][k]), alloc, p, k, opt, tuner)

    ref = conf(p["existing"])
    if tags:
        for k in tags:
            assert conf(k) == ref
            stats = measure(p, k, api["result"])
            with (work / k / "checked.json").open("x") as f:
                json.dump(stats, f, allow_nan=False, indent=2)
            print(k, stats["wdl"], stats["rate"], stats["endings"])
    else:
        data = {k: read(work / k / "checked.json") for k in p["new_runs"]}
        print(json.dumps(summary(p, data, api["compare"]), allow_nan=False, indent=2))


if __name__ == "__main__":
    assert __debug__
    main(*map(Path, sys.argv[1:5]), sys.argv[5:])
