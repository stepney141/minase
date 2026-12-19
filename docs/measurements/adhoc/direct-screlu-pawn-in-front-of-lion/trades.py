"""Compare trades in the same 211 openings after the first choice and reply."""
from pathlib import Path
import json
import runpy
import sys

HERE = Path(__file__).resolve().parent


def exchanges(replay, api, value, case, moves):
    opening = case["opening"]
    n = len(opening)
    history = list(replay(api, value, (opening + moves)[:100]))
    assert len(history) == 100
    sign = 1 - 2 * (n % 2)
    base = history[n - 1][0]
    change = [(v - base) * sign for v, _ in history[n:]]
    return dict(
        after_three=change[2],
        after_ten=change[9],
        at_100=change[-1],
        opponent_takes=history[n + 1][1],
        own_takes=history[n + 2][1],
    )


def summarize(sample, pairs, group, key):
    before, after = zip(*[(a[key], b[key]) for i, (a, b) in enumerate(pairs) if i in group])
    diff = [b - a for a, b in zip(before, after, strict=True)]
    return dict(sums=[sum(before), sum(after)], diff=sample(diff),
                lower=sum(x <= -1500 for x in diff), higher=sum(x >= 1500 for x in diff))


def main(base, roots, folder):
    assert __debug__
    source = runpy.run_path(str(HERE / "analyze.py"))
    sample = source["sample"]
    replay = runpy.run_path(str(base / "direct-screlu-before-lead/boundary.py"))["replay"]
    layout = base.parent / "nnue-outcome-regression/nnue-outcome-regression-fit"
    api = runpy.run_path(str(layout / "placement_distance.py"))
    audit = base.parents[1] / "audits/gen3-network-against-v2-6-0-2026-12-06"
    value = runpy.run_path(str(audit / "analyze.py"))["value"]
    rows = list(map(json.loads, roots.read_bytes().splitlines()))
    full = set(range(len(rows)))
    selected = {i for i, r in enumerate(rows) if r["C"][1][0] == r["push"]}
    lion = {i for i, r in enumerate(rows) if source["path"](r["G"][0][0])[0] == r["lion"]}
    assert (len(full), len(selected), len(lion)) == (211, 69, 110)
    def gain(row, k, budget):
        start = row["opening"]
        steps = list(replay(api, value, start + [row[k][budget][0]]))
        return (steps[-1][0] - steps[-2][0]) * (1 - 2 * (len(start) % 2))

    large = {i for i, r in enumerate(rows) if gain(r, "G", 0) >= 1500}
    other = {i for i, r in enumerate(rows) if gain(r, "C", 1) >= 1500}
    result = dict(large=sorted(i + 1 for i in large), matched=len(other & large),
                  extra=len(other - large), push=len(selected & large))
    for label in ("GC", "CC"):
        pairs, scores = [], []
        for n, r in enumerate(rows, 1):
            values, score = [], []
            for k in ("actual", "push"):
                points, activity = source["load_case"](folder, label, n, r, k)
                moves = json.loads((folder / f"{label}-{n:03d}-{k}.json").read_bytes())["moves"]
                measures = exchanges(replay, api, value, r, moves)
                measures["lion_takes"] = activity["captured"]
                values.append(measures)
                score.append(points)
            pairs.append(values)
            scores.append(score)
        totals = {k: summarize(sample, pairs, full, k) for k in pairs[0][0]}
        partial = {k: summarize(sample, pairs, group, "after_ten")
                   for k, group in [("lion", lion), ("selected", selected), ("others", full - {140})]}
        groups = {}
        for name, subset in [("large", large), ("small", full - large)]:
            diffs = [b - a for i, (a, b) in enumerate(scores) if i in subset and None not in (a, b)]
            groups[name] = dict(ten=summarize(sample, pairs, subset, "after_ten"),
                                end=summarize(sample, pairs, subset, "at_100"), score=sample(diffs))
        losses = {i for i, (a, b) in enumerate(pairs) if b["after_ten"] - a["after_ten"] <= -1500}
        result[label] = dict(totals=totals, partial=partial, groups=groups, example=pairs[140],
                             common=len(losses & large))
    print(json.dumps(result, indent=2, allow_nan=False))


if __name__ == "__main__":
    main(*map(Path, sys.argv[1:]))
