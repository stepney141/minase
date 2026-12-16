"""Compare endpoint rankings against both continuations, averaging the two colors first."""

import json
import runpy
import sys
from math import sqrt
from pathlib import Path
from statistics import NormalDist, mean, stdev


def interval(xs, z):
    assert len(xs) == 199
    m = mean(xs)
    r = z * stdev(xs) / sqrt(len(xs))
    return [m - r, m + r]


def effect(signs, labels, tests):
    """1 selects C, -1 selects G. Differences of selectors range from -2 to 2."""
    assert len(signs) == len(labels) == 398
    values = []
    bound = 0
    for choice, pair in zip(signs, labels, strict=True):
        late = []
        for key in "GC":
            c, g = pair["C" + key], pair["G" + key]
            bound += abs(choice) * (int(c is None) + int(g is None)) / 8
            late.append(
                choice * ((0.5 if c is None else c) - (0.5 if g is None else g)) / 2
            )
        values.append([*late, mean(late)])
    both = {}
    for index, key in enumerate(["G", "C", "both"]):
        games = [v[index] for v in values]
        xs = [(a + b) / 2 for a, b in zip(games[::2], games[1::2], strict=True)]
        both[key] = dict(mean=mean(xs), interval=interval(xs, 1.96))
    result = both["both"]
    radius = bound / len(labels)
    result["bounds"] = [result["mean"] - radius, result["mean"] + radius]
    if tests:
        means = [
            mean([a[2], b[2]]) for a, b in zip(values[::2], values[1::2], strict=True)
        ]
        result["adjusted"] = interval(
            means, NormalDist().inv_cdf(1 - 0.05 / (2 * tests))
        )
    return both


def ranking(row):
    item = row["search"]
    if not item["depth"]:
        assert item["raw"] is None and item["unit"] is None
        return None
    if item["unit"] == "mate":
        n = int(item["raw"])
        assert n != 0
        return (1 if n > 0 else -1, -n)
    assert item["unit"] == "cp"
    return (0, int(item["raw"]))


def select(c, g):
    if c is None or g is None:
        return 0
    return int(c > g) - int(c < g)


def outcomes(source, games):
    labels = []
    for item, start in source["endpoints"](games):
        if item["network"] == "G":
            labels.append({})
        record = labels[-1]
        for late, result in item["after"].items():
            side = start["side"]
            count = len(start["moves"]) + len(result["moves"])
            status = result["status"]
            if status == "ongoing":
                assert count == 4096
                value = None
            elif status.startswith("draw "):
                value = 0.5
            else:
                assert status.startswith(("win white ", "win black "))
                value = int(status.split()[1] == ("black", "white")[side])
            record[item["network"] + late] = value
    assert len(labels) == 398 and all(
        set(r) == {"GG", "GC", "CG", "CC"} for r in labels
    )
    return labels


def read_ratings(plan, folder, material):
    actions = {}
    metadata = {}
    states = []
    for label in plan["networks"]:
        rows = [
            json.loads(s)
            for s in (folder / (label + ".jsonl")).read_text().splitlines()
        ]
        assert len(rows) == 796
        branch = [(r["idx"], r["path"], r["state"]) for r in rows]
        if not states:
            states = branch
        assert branch == states
        methods = {
            "static": lambda r: r["fields"]["evaluation"],
            "search": ranking,
        }
        if label == "c":

            def price(row):
                board, side = row["state"].split()[4:6]
                assert side in ("b", "w")
                return material(board) * (1 if side == "b" else -1)

            methods["material"] = price
        for kind, get in methods.items():
            ident = kind if kind == "material" else label + "-" + kind
            signs = []
            for g, c in zip(rows[::2], rows[1::2], strict=True):
                assert [g["path"], c["path"]] == ["G", "C"] and g["idx"] == c["idx"]
                signs.append(select(get(c), get(g)))
            actions[ident] = signs
            metadata[ident] = {
                "actions": [signs.count(t) for t in [-1, 0, 1]],
                "missing": sum(get(r) is None for r in rows),
            }
    return states, actions, metadata


def disagreement(actions):
    """Compare reversal rates for the same games, grouping opposite colors."""
    outputs = {}
    for left, pivot, right in [("g", "j", "u"), ("qa", "j", "u"), ("qa", "y", "x")]:
        for method in ("static", "search"):
            a, b, c = [actions[k + "-" + method] for k in (left, pivot, right)]
            triples = list(zip(a, b, c, strict=True))
            first = [int(x * y < 0) for x, y, _ in triples]
            second = [int(y * z < 0) for _, y, z in triples]
            changes = [p - q for p, q in zip(first, second, strict=True)]
            by_pair = [
                (p + q) / 2 for p, q in zip(changes[::2], changes[1::2], strict=True)
            ]
            out = dict(
                left=sum(first),
                right=sum(second),
                both=sum(x == y == 1 for x, y in zip(first, second, strict=True)),
                ties=sum(0 in t for t in triples),
                delta=mean(by_pair),
                interval=interval(by_pair, 1.96),
            )
            if left == "qa":
                out["adjusted"] = interval(by_pair, NormalDist().inv_cdf(1 - 0.05 / 8))
            outputs["-".join([left, pivot, right, method])] = out
    return outputs


def analyze(base, games, folder):
    source = runpy.run_path(str(Path(__file__).with_name("score.py")))
    plan = source["PLAN"]
    price = base / "../../audits/gen3-network-against-v2-6-0-2026-12-06/analyze.py"
    states, actions, data = read_ratings(
        plan, folder, runpy.run_path(str(price))["material"]
    )
    expected = [
        (item["idx"], item["network"]) for item, _ in source["endpoints"](games)
    ]
    assert [(i, k) for i, k, _ in states] == expected
    labels = outcomes(source, games)
    counts = {
        k: [sum(row[k] == v for row in labels) for v in (1, 0, 0.5, None)]
        for k in labels[0]
    }
    actions["best"] = []
    for record in labels:
        score = {
            k: mean([0.5 if v is None else v for t, v in record.items() if t[0] == k])
            for k in "GC"
        }
        actions["best"].append(select(score["C"], score["G"]))
    results = {ident: effect(a, labels, 0) for ident, a in actions.items()}

    def compare(a, b, n=0):
        diff = [p - q for p, q in zip(actions[a], actions[b], strict=True)]
        r = effect(diff, labels, n)
        r["different"] = sum(d != 0 for d in diff)
        r["reverse"] = sum(abs(d) == 2 for d in diff)
        return r

    count = 2 * len(plan["contrasts"])
    pairs = {}
    side = {}
    for method in ("static", "search"):
        for a, b in plan["contrasts"]:
            pairs[f"{a}-{b}-{method}"] = compare(
                a + "-" + method, b + "-" + method, count
            )
        for a, b in [("qc", "qa"), ("qd", "qb"), ("qb", "qa"), ("qd", "qc")]:
            side[f"{a}-{b}-{method}"] = compare(a + "-" + method, b + "-" + method)
    gains = {k: compare(k + "-search", k + "-static") for k in plan["networks"]}
    return dict(
        counts=counts,
        metadata=data,
        estimates=results,
        contrasts=pairs,
        gain=gains,
        loss_scale=side,
        disagreement=disagreement(actions),
    )


if __name__ == "__main__":
    assert __debug__
    print(json.dumps(analyze(*map(Path, sys.argv[1:])), sort_keys=True, indent=1))
