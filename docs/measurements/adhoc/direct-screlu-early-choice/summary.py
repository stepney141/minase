"""Resample opening pairs with a shared set of draws for the different branches."""

import json
import runpy
import sys
from collections import Counter
from pathlib import Path

import numpy as np

game = runpy.run_path(str(Path(__file__).with_name("play.py")))
primary = ["c-u", "u-j", "j-g"]


def groups(design):
    return {"through": ["c", "u", "j", "g", "two", "other"], **design["fixed"]}


def measures(d, early, trade, tools, rows, tasks, design):
    paired = runpy.run_path(str(trade / "paired.py"))
    referee = tools / "target/release/referee"
    nodes = design["nodes"]
    lines, results = [], []
    uses = {}
    known = json.loads((early / "window.json").read_bytes())
    assert len(list((d / "fixed").glob("*.json"))) == len(tasks) * sum(
        map(len, design["fixed"].values())
    )
    assert len(list((d / "through").glob("*.json"))) == 4 * len(tasks)
    for i, task in enumerate(tasks):
        side = ("black", "white")[task["side"]]
        assert len(task["moves"]) == 60 + task["side"]
        row = rows[task["row"]]
        assert task["cluster"] == row["cluster"]
        entry = {"row": task["row"], "cluster": task["cluster"], "index": i}
        moves = {}
        for group, labels in groups(design).items():
            block = entry[group] = {}
            for w in labels:
                source = "new"
                if group == "through":
                    reuse = w in ("g", "c")
                    folder = early / "both" if reuse else d / group
                    index = task["slot"] if reuse else i
                    tag = w
                    if reuse:
                        source = "reused"
                else:
                    folder = d / "fixed"
                    index, tag = i, w + group
                item, line = paired["load"](folder, index, task, tag, side, nodes)
                lines.append(line)
                if len(lines) == 80:
                    paired["verify"](lines, referee)
                    lines.clear()
                path = item.pop("moves")
                assert path
                if group == "through":
                    moves[w] = path
                else:
                    record = json.loads((folder / f"{index:04d}-{tag}.json").read_bytes())
                    source = record["source"]
                    assert source in ("terminal", "reused", "new")
                    assert record["stop"] == len(task["moves"]) + min(60, len(path))
                    assert (len(path) <= 60) == (source == "terminal")
                    assert moves[w][0] == path[0]
                    if group[0] == "c":
                        assert moves[w][:60] == path[:60]
                        if len(path) <= 60:
                            assert item["status"] == entry["through"][w]["status"]
                    same = False
                    if w in known and group[0] == "c" and len(path) > 60:
                        ref = known[w][i]
                        same = ref["moves"] == task["moves"] + path[:60]
                        if same:
                            old = game["line"](paired, early / ("from-" + w), ref, group[1], i, nodes)
                            assert old["moves"] == path[60:] and old["status"] == item["status"]
                    assert same == (source == "reused")
                uses.setdefault(group + ":" + w, Counter())[source] += 1
                block[w] = {**item, "first": path[0]}
        results.append(entry)
    if lines:
        paired["verify"](lines, referee)
    return results, uses


def sampler(rows, data):
    clusters = {}
    for r in rows:
        key = tuple(r["cluster"])
        clusters.setdefault(key, len(clusters))
    assert len(clusters) == 200
    ids = np.array([clusters[tuple(r["cluster"])] for r in data])
    assert len(ids) == 343 and len(set(ids)) == 179
    draws = np.random.default_rng(1).integers(200, size=(20000, 200))
    cnt = np.zeros((len(draws), 200), dtype=np.int16)
    np.add.at(cnt, (np.arange(len(draws))[:, None], draws), 1)
    weight = cnt[:, ids].astype(float)
    size = weight.sum(1)
    assert size.min() > 0
    return weight / size[:, None]


def summarize(rows, data, design):
    weight = sampler(rows, data)
    score, cutoff, first, rates = {}, {}, {}, {}
    for group, labels in groups(design).items():
        rates[group] = {}
        for w in labels:
            runs = [r[group][w] for r in data]
            key = group, w
            s = score[key] = np.array([x["score"] for x in runs])
            cap = cutoff[key] = np.array([x["cutoff"] for x in runs])
            first[key] = np.array([x["first"] for x in runs])
            wins, losses = int(sum(s == 1)), int(sum(s == 0))
            n = int(sum(cap))
            rates[group][w] = {
                "outcomes": [wins, losses, len(s) - wins - losses - n, n],
                "mean": float(s.mean()),
                "moves": sum(x["turns"] for x in runs),
                "zero": sum(len(x["zero"]) for x in runs),
            }

    def estimate(terms):
        diff = sum(k * score[pair] for pair, k in terms.items())
        span = 0.5 * sum(abs(k) * cutoff[pair] for pair, k in terms.items())
        bootstrap = weight @ diff
        return {
            "effect": float(diff.mean()),
            "interval": np.quantile(bootstrap, [0.025, 0.975]).tolist(),
            "family": np.quantile(bootstrap, [0.025 / 3, 1 - 0.025 / 3]).tolist(),
            "bounds": [float((diff - span).mean()), float((diff + span).mean())],
            "up_equal_down": [int(sum(diff > 0)), int(sum(diff == 0)), int(sum(diff < 0))],
        }

    contrasts, changes = {}, {}
    for group, labels in groups(design).items():
        comparisons = ["c-u", "u-j"]
        if "g" in labels:
            comparisons += ["j-g", "c-g"]
        if "two" in labels:
            comparisons += ["two-u", "other-u", "c-two", "c-other"]
        contrasts[group] = {}
        changes[group] = {}
        for name in comparisons:
            a, b = name.split("-")
            terms = {(group, a): 1, (group, b): -1}
            item = estimate(terms)
            item["same_first"] = int(sum(first[group, a] == first[group, b]))
            if group != "cg":
                terms["cg", a], terms["cg", b] = -1, 1
                changes[group][name] = estimate(terms)
            contrasts[group][name] = item
        if "two" in labels:
            contrasts[group]["joint"] = estimate({
                (group, "c"): 1, (group, "u"): 1, (group, "two"): -1, (group, "other"): -1
            })
        if "g" in labels:
            q = contrasts[group]
            assert abs(sum(q[k]["effect"] for k in primary) - q["c-g"]["effect"]) < 1e-12
    return {"rates": rates, "contrasts": contrasts, "changes": changes}


def main(d, early, lead, study, previous, trade, tools):
    assert __debug__
    design, _, _, rows, tasks = game["inputs"](d, early, lead, study, previous)
    data, sources = measures(d, early, trade, tools, rows, tasks, design)
    report = summarize(rows, data, design)
    report["sources"] = sources
    print(json.dumps(report, allow_nan=False))


if __name__ == "__main__":
    main(*map(Path, sys.argv[1:]))
