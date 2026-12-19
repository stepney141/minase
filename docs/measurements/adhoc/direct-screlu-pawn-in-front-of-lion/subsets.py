"""Compare the pawn push by the original move, C's selection and the continuation."""
import json
from math import sqrt
from pathlib import Path
import runpy
from statistics import mean, variance
import sys


def counts(a, first):
    assert not first["lost"]
    return [int(a[k] > first[k]) for k in ("moves", "victims")] + [a["lost"]]


def summarize(sets):
    out = {}
    for col, key in enumerate(["score", "moved", "captured", "lost"]):
        rows, errors = [], []
        for group in (True, False):
            cases = [p[col] for p in sets[group] if None not in p[col]]
            diffs = [b - a for a, b in cases]
            margin = variance(diffs) / len(diffs)
            m = mean(diffs)
            half = 1.96 * sqrt(margin)
            rows.append(dict(n=len(cases), wins_or_events=list(map(sum, zip(*cases, strict=True))),
                             change=m, ci=[m - half, m + half]))
            errors.append(margin)
        difference = rows[0]["change"] - rows[1]["change"]
        width = 1.96 * sqrt(sum(errors))
        out[key] = dict(groups=rows, gap=difference, ci=[difference - width, difference + width])
    return out


def compare(api, roots, evidence, tag):
    groups = {True: [], False: []}
    all_pairs = []
    for n, r in enumerate(roots, 1):
        row = []
        for key, first in zip(["actual", "push"], [r["G"][0][0], r["push"]], strict=True):
            score, full = api["load_case"](evidence, tag, n, r, key)
            one = api["activity"](r, [first])
            row.append((score, *counts(full, one)))
        group = r["G"][0][0].startswith(r["lion"])
        assert row[0][3] in (0, 1) and row[1][3] in (0, 1)
        paired = list(zip(*row, strict=True))
        groups[group].append(paired)
        all_pairs.append(paired)
    assert [len(groups[k]) for k in (True, False)] == [110, 101]
    result = summarize(groups)
    report = dict(subsets=result, all={key:api["sample"]([p[i][1] - p[i][0] for p in all_pairs
                                                       if None not in p[i]])
                                     for i, key in enumerate(result)})
    return report, [p[0] for p in all_pairs]


def paired(sample, rows):
    # Sum the positive terms and subtract the negative terms even for interval endpoints.
    observed = [sum(plus) - sum(minus) for plus, minus in rows if None not in plus + minus]
    bounds = []
    for fill in (0, 1):
        bounds.append(mean(
            sum(fill if x is None else x for x in plus)
            - sum(1 - fill if x is None else x for x in minus)
            for plus, minus in rows
        ))
    return dict(**sample(observed), bounds=bounds)


def joint(sample, roots, scores):
    chosen = [r["C"][1][0] == r["push"] for r in roots]
    assert sum(chosen) == 69
    effects = {}
    for tag, pairs in scores.items():
        rows = [([p], [a]) for a, p in pairs]
        selected = []
        skipped = []
        by_choice = []
        for yes, row in zip(chosen, rows, strict=True):
            if yes:
                selected.append(row)
                by_choice.append(row)
            else:
                skipped.append(row)
                by_choice.append(([0], [0]))
        yes = paired(sample, selected)
        no = paired(sample, skipped)
        gap = yes["mean"] - no["mean"]
        radius = sqrt(sum((s["ci"][1] - s["mean"]) ** 2 for s in (yes, no)))
        effects[tag] = dict(selected=yes, skipped=no, selective=paired(sample, by_choice),
                            gap=gap, ci=[gap - radius, gap + radius])
    rows = [
        ([cp, ga], [ca, gp])
        for (ga, gp), (ca, cp) in zip(scores["GC"], scores["CC"], strict=True)
    ]
    effects["difference"] = paired(sample, rows)
    return effects


if __name__ == "__main__":
    data, games, *tags = sys.argv[1:]
    roots = [json.loads(s) for s in Path(data).read_text().splitlines()]
    if len(roots) != 211 or tags not in (["GC"], ["GC", "CC"]):
        raise ValueError("expected 211 starts and all completed arms")
    api = runpy.run_path(str(Path(__file__).with_name("analyze.py")))
    output, scores = {}, {}
    for tag in tags:
        output[tag], scores[tag] = compare(api, roots, Path(games), tag)
    if "CC" in tags:
        output["joint"] = joint(api["sample"], roots, scores)
    print(json.dumps(output, indent=2, allow_nan=False))
