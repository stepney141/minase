"""Compare the direct secondary-key use with all other uses of the same table."""

import json
import sys
from collections import Counter
from hashlib import sha256
from math import sqrt
from pathlib import Path
from statistics import NormalDist, mean, stdev


def read(path):
    return json.loads(path.read_bytes())


def settings(d, plan, jobs, tag):
    run = Path("data/matches") / plan["folders"][tag]
    conf = read(run / "manifest.json")
    [call] = read(run / "invocations.json")
    assert call["runner"] == {"version": plan["runner"], "sha256": plan["runner_sha256"]}
    assert call["target_pairs"] == plan["openings"] and conf["mode"] == {"kind": "elo"}
    assert conf.pop("concurrency") == jobs[tag][0]
    assert conf["rules_source"] == plan["rules"] and not conf["ponder"]
    assert conf["max_ply"] == plan["max_ply"] and conf["seed"] == plan["seed"]
    ev, order = plan["factors"][tag]
    assert ev == plan["labels"][tag][0] and (ev != order) == (tag in plan["new_runs"])
    for role, key in zip(["candidate", "baseline"], plan["labels"][tag], strict=True):
        a = conf[role]
        assert conf["engine_threads"][role] == plan["threads"] == 1
        assert conf["hash_mb"][role] == plan["hash_mb"] == 256
        assert a["limit"] == {"kind": "fixed", "nodes": plan["nodes"], "depth": None}
        h = plan["converted_sha256"][key]
        [(option, path)] = a.pop("options")
        assert option == "EvalFile" and Path(path).name == h + ".bin"
        assert a.pop("network_sha256") == h
        e = a.pop("identity")
        root = e.pop("working_directory")
        assert Path(root).is_absolute()
        if ev == order or role == "baseline":
            assert e == {
                "kind": "commit",
                "hash": plan["commit"],
                "sha256": plan["binary"],
                "args": [],
            }
        else:
            program = Path(e.pop("program"))
            assert program.is_absolute() and program.name == "order-" + order
            assert e == {"kind": "command", "args": ["--protocol", "usi"], "protocol": "usi"}
            stored = read(d / "build.json")[program.name]
            assert stored == sha256((d / program.name).read_bytes()).hexdigest()
    return conf


def result(game):
    t = game["termination"]
    if t["kind"] == "cutoff":
        return None
    if t["kind"] == "adjudicated_draw":
        return 0.5
    assert t["kind"] == "adjudicated_win" and t["winner"] in ("black", "white")
    return int(t["winner"] == game["candidate_color"])


def pair(d, plan, jobs, k):
    reference = plan["existing"]
    assert settings(d, plan, jobs, k) == settings(d, plan, jobs, reference)
    base, folder = [Path("data/matches", plan["folders"][tag], "pairs") for tag in (reference, k)]
    scores, low, high = [], [], []
    effort = [Counter(), Counter()]
    outcomes = Counter()
    endings = Counter()
    for num in range(1, plan["openings"] + 1):
        name = f"{num:020d}.json"
        old, row = [read(f / name) for f in [base, folder]]
        assert old["pair_number"] == row["pair_number"] == num
        assert all(row[key] == old[key] for key in ("opening", "pair_seed"))
        partial = []
        for g, r, color in zip(row["games"], old["games"], ("black", "white"), strict=True):
            assert g["candidate_color"] == r["candidate_color"] == color
            assert all(g[key] == r[key] for key in ("candidate_seed", "baseline_seed"))
            for t in g["turns"]:
                e = effort[int(t["side"] != color)]
                if t["stop_reason"] == "depth":
                    assert t["evaluation"]["depth"] == 256
                    assert t["evaluation"]["bound"] == "exact"
                    assert t["completed_time_ms"] is not None
                    e["depth_cap"] += 1
                else:
                    assert t["stop_reason"] == "nodes"
                e["moves"] += 1
                if t["evaluation"] is None:
                    assert t["completed_time_ms"] is None
                    e["no_depth"] += 1
                else:
                    e["sum_depth"] += t["evaluation"]["depth"]
            partial.append(result(g))
            endings[g["termination"]["kind"]] += 1
        b = sum(x for x in partial if x is not None)
        n = partial.count(None)
        low.append(b / 2)
        high.append((b + n) / 2)
        if n:
            assert row["category"] is None
            scores.append(None)
        else:
            assert row["category"] == b * 2
            scores.append(b / 2)
            outcomes.update(partial)
    return {
        "rate": mean(s for s in scores if s is not None),
        "scores": scores,
        "lower": low,
        "upper": high,
        "wdl": [outcomes[k] for k in [1, 0.5, 0]],
        "effort": effort,
        "endings": endings,
    }


def compare(rows, weights, multiplier):
    assert rows and len(rows) == len(weights)
    values = []
    lower = upper = 0
    for i in range(200):
        block = []
        for series, w in zip(rows, weights, strict=True):
            lo, hi, s = series["lower"][i], series["upper"][i], series["scores"][i]
            assert 0 <= lo <= hi <= 1
            lower += min(w * lo, w * hi)
            upper += max(w * lo, w * hi)
            if s is not None:
                assert s == lo == hi
                block.append(w * s)
        if len(block) == len(rows):
            values.append(sum(block))
    n = len(values)
    mu = mean(values)
    se = stdev(values) / sqrt(n)
    result = {
        "n": n,
        "mean": mu,
        "se": se,
        "interval": [mu - 1.96 * se, mu + 1.96 * se],
        "bounds": [lower / 200, upper / 200],
    }
    if multiplier:
        result["simultaneous"] = [mu - multiplier * se, mu + multiplier * se]
    return result


def summarize(plan, records):
    groups = plan["groups"]
    table = {}
    assert set(groups) == {"g", "j"}
    z = NormalDist().inv_cdf(1 - 0.05 / 8)
    terms = plan["terms"]
    for opponent, items in groups.items():
        assert [plan["factors"][k] for k in items] == [list(s) for s in ("uu", "cu", "uc", "cc")]
        assert all(plan["labels"][k][1] == opponent for k in items)
        data = [records[k] for k in items]
        rows = {
            label: compare(data, v, z if label in ("order", "score") else None)
            for label, v in terms.items()
        }
        rows.update({k: compare(data, [int(id == k) for id in items], None) for k in items})
        assert len({v["n"] for v in rows.values()}) == 1
        table[opponent] = rows
    data = [records[k] for k in groups["g"] + groups["j"]]
    table["g-j"] = {label: compare(data, v + [-w for w in v], None) for label, v in terms.items()}
    return table


def main(d, tags):
    plan = read(d / "policy.json")
    jobs = read(d / "allocation.json")["jobs"]
    assert plan["openings"] == 200
    if tags:
        for k in tags:
            stats = pair(d, plan, jobs, k)
            with (d / k / "checked.json").open("x") as f:
                json.dump(stats, f, allow_nan=False, indent=2)
            print(k, stats["wdl"], stats["rate"], stats["endings"])
        return
    records = {k: read(d / k / "checked.json") for k in plan["labels"]}
    print(json.dumps(summarize(plan, records), allow_nan=False, indent=2))


if __name__ == "__main__":
    assert __debug__
    main(Path(sys.argv[1]), sys.argv[2:])
