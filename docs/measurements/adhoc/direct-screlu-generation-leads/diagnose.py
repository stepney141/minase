"""Compare first-move predictions and paired continuation results at identical roots."""

import json
import runpy
import sys
from pathlib import Path

import numpy as np


def original(case):
    name, pair, game, role, threshold = case["key"]
    record = json.loads(Path("data/matches", name, "pairs", f"{pair:020}.json").read_bytes())
    assert record["pair_number"] == pair and threshold == 1500
    g = record["games"][game - 1]
    side = ("black", "white")[case["side"]]
    assert (g["candidate_color"] == side) == (role == 0)
    start = record["opening"]["moves"]
    n = len(case["moves"]) - len(start)
    assert n >= 0 and case["moves"] == start + [t["response"]["usi"] for t in g["turns"][:n]]
    turn = g["turns"][n]
    assert turn["side"] == side and g["termination"]["winner"] in ("black", "white")
    return turn["response"]["usi"], int(g["termination"]["winner"] == side)


def assemble(d, study, previous, trade, group, probes):
    lib = runpy.run_path(str(d / "replay.py"))
    protocol, _plan, _shared, _source, cases = lib["inputs"](d, study, previous, group)
    paired = runpy.run_path(str(trade / "paired.py"))
    rank = runpy.run_path(str(trade / "choose.py"))["rank"]
    rows = []
    for i, (q, r) in enumerate(zip(probes, cases, strict=True)):
        assert q["index"] == i and q["key"] == r["key"] and q["group"] == group
        move, real = original(r)
        assert r["cluster"][1] == r["key"][1]
        row = {
            "cluster": r["cluster"],
            "ply": len(r["moves"]),
            "original": real,
            "same": q[group[0]]["best"] == move,
            "score": {},
            "static": {},
            "search": {},
            "partial": {},
        }
        for k in "gcjv":
            o, _ = paired["load"](
                d / group, i, r, k, ("black", "white")[r["side"]], protocol["nodes"]
            )
            assert q[k]["best"] == o["moves"][0]
            s = q[k]["search"]
            assert (s is None) == (q[k]["depth"] == 0)
            if not q[k]["partial"]:
                assert (s is None) == (row["ply"] + 1 in o["zero"])
            row["score"][k] = o["score"]
            row["static"][k] = (1, q[k]["static"])
            row["partial"][k] = q[k]["partial"]
            if s is not None:
                row["search"][k] = rank(s)
        row["complete"] = {col: all(k in row[col] for k in "gcjv") for col in ("static", "search")}
        rows.append(row)
    assert [len(rows), sum(r["original"] for r in rows)] == {"g15": [282, 148], "c15": [169, 166]}[
        group
    ]
    return rows


def bootstrap(rows):
    groups = {}
    index = [groups.setdefault(tuple(r["cluster"]), len(groups)) for r in rows]
    n = len(groups)
    draws = np.random.default_rng(1).multinomial(n, [1 / n] * n, 10000)
    return np.vstack((np.ones(n, dtype=int), draws))[:, index]


def auc(scores, wins, weights):
    # The numerator gives one point per correctly ordered win/loss pair, half per tie.
    order = sorted(range(len(scores)), key=scores.__getitem__)
    groups = [i for i, j in enumerate(order) if i == 0 or scores[order[i - 1]] != scores[j]]
    blocks = []
    for part in np.array_split(weights, 25):
        win = np.add.reduceat((part * wins)[:, order], groups, axis=1)
        loss = np.add.reduceat((part * (1 - wins))[:, order], groups, axis=1)
        total = win.sum(axis=1) * loss.sum(axis=1)
        num = (win * (2 * np.cumsum(loss, axis=1) - loss)).sum(axis=1)
        blocks.append(np.divide(num, 2 * total, where=total > 0, out=np.full(len(part), np.nan)))
    answer = np.concatenate(blocks)
    assert np.all(np.isnan(answer) | ((answer >= 0) & (answer <= 1)))
    return answer


def discrimination(rows, method, target, weights):
    keep = [i for i, r in enumerate(rows) if r["complete"][method] and r["score"][target] != 0.5]
    result = np.array([rows[i]["score"][target] for i in keep], dtype=int)
    counts = [int(result.sum()), int((1 - result).sum())]
    if not all(counts):
        return {"counts": counts}
    sample = weights[:, keep]
    stats = {}
    for k in "gcjv":
        values = [rows[i][method][k] for i in keep]
        z = auc(values, result, sample)
        exact = sum(
            (a > b) + 0.5 * (a == b)
            for a, w in zip(values, result)
            if w
            for b, v in zip(values, result)
            if not v
        )
        assert abs(exact / (counts[0] * counts[1]) - z[0]) < 1e-12
        stats[k] = z
    result = {"counts": counts, "auc": {k: float(z[0]) for k, z in stats.items()}}
    for pair in ("cg", "vj", "jg"):
        a, b = pair
        diff = stats[a] - stats[b]
        missing = int(np.isnan(diff[1:]).sum())
        record = {"difference": float(diff[0]), "degenerate": missing}
        if not missing:
            record["interval"] = np.quantile(diff[1:], [0.025, 0.975]).tolist()
        result[pair] = record
    return result


def population(d, rows):
    # Leave the games where G never reached the threshold untouched.
    expected = json.loads((d / "diagnosis.json").read_bytes())["score_sha256"]
    verified = runpy.run_path(str(d / "replay.py"))["verified"]
    pair_scores = json.loads(verified(d.parent / "gc3" / "checked.json", expected))["scores"]
    assert len(pair_scores) == 200 and sum(pair_scores) == 121.75
    original = 1 - np.array(pair_scores)
    rates = {}
    draws = np.random.default_rng(1).multinomial(200, [1 / 200] * 200, 10000)
    parts = {}
    for k in "gc":
        increment = np.zeros(200)
        for r in rows:
            pair = r["cluster"][1]
            assert 1 <= pair <= 200
            increment[pair - 1] += (r["score"][k] - r["original"]) / 2
        values = original + increment
        assert np.all((values >= 0) & (values <= 1))
        rates[k] = values.mean().item()
        assert abs(rates[k] - (8.5 + sum(r["score"][k] for r in rows)) / 400) < 1e-12
        parts[k] = values
    diff = parts["c"] - parts["g"]
    return {
        "rates": rates,
        "diff": float(diff.mean()),
        "interval": np.quantile(draws @ diff / 200, [0.025, 0.975]).tolist(),
    }


def outcomes(rows, pair="cg"):
    return {
        "n": len(rows),
        "original": sum(r["original"] for r in rows),
        "totals": {k: sum(r["score"][k] for r in rows) for k in "gcjv"},
        "only": [
            sum(r["score"][a] == 1 and r["score"][b] == 0 for r in rows)
            for a, b in (pair, pair[::-1])
        ],
        "losses": sum(all(score == 0 for score in r["score"].values()) for r in rows),
        "wins": sum(all(score == 1 for score in r["score"].values()) for r in rows),
    }


def contingency(rows, method, pair):
    bins = {"++": [], "+-": [], "-+": [], "--": []}
    for r in rows:
        if r["complete"][method]:
            key = "".join("+" if r[method][s] > (1, 0) else "-" for s in pair)
            bins[key].append(r)
    return {key: outcomes(selection, pair) for key, selection in bins.items()}


def summary(rows, source):
    result = outcomes(rows)
    result["agreement"] = [
        [
            sum(r["same"] == same and (r["original"] == r["score"][source]) == agree for r in rows)
            for agree in (True, False)
        ]
        for same in (True, False)
    ]
    result["periods"] = [
        outcomes([r for r in rows if (r["ply"] <= 160) == early]) for early in (True, False)
    ]
    result["partial"] = {k: sum(r["partial"][k] for r in rows) for k in "gcjv"}
    result["missing"] = {k: sum(k not in r["search"] for r in rows) for k in "gcjv"}
    weights = bootstrap(rows)
    for method in ("static", "search"):
        result[method] = {
            "bins": {pair: contingency(rows, method, pair) for pair in ("cg", "vj", "jg")},
            "auc": {k: discrimination(rows, method, k, weights) for k in "jvgc"},
            "zeros": {
                k: sum(k in r[method] and r[method][k] == (1, 0) for r in rows) for k in "gcjv"
            },
        }
    return result


def main(d, study, previous, trade, tools, replay):
    probes = list(map(json.loads, (d / "probes.jsonl").read_text().splitlines()))
    assert len(probes) == 451
    report = {}
    for group in ("g15", "c15"):
        rows = assemble(
            d, study, previous, trade, group, [q for q in probes if q["group"] == group]
        )
        report[group] = summary(rows, group[0])
        if group == "g15":
            report[group]["population"] = population(d, rows)
    print(json.dumps(report, indent=2, allow_nan=False))


if __name__ == "__main__":
    main(*map(Path, sys.argv[1:]))
