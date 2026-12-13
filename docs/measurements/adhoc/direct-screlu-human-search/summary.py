"""Compare equal-budget settings and larger limits on the same game prefixes."""
from pathlib import Path
from statistics import mean
import json
import runpy
import sys

helpers = runpy.run_path(sys.argv[1])
read, score = helpers["read"], helpers["score"]
direction = helpers["direction"]
concordance = helpers["concordance"]
inputs = read(Path(sys.argv[2]))
n = len(inputs)
assert n == 11273 and len({(x["game"], x["stage"]) for x in inputs}) == n
directory = Path(sys.argv[3])
runs = {}
for setting in ("gen3", "direct", "trial"):
    for limit in (20000, 80000):
        label = f"{setting}-{limit}"
        data = read(directory / (label + ".jsonl"))
        assert len(data) == n
        for r, row in zip(inputs, data, strict=True):
            assert (r["game"], r["stage"]) == (row["game"], row["stage"])
            assert row["kind"] == ("LayerStack" if setting == "gen3" else "Direct")
            assert row["legal"] > 0 and 0 < row["nodes"] <= limit
        runs[label] = data

for i in range(n):
    assert len({rows[i]["legal"] for rows in runs.values()}) == 1
    for evaluation in ("LayerStack", "Direct"):
        assert len({rows[i]["static"] for rows in runs.values()
                    if rows[i]["kind"] == evaluation}) == 1


def decisions(rows, indices):
    return [direction(inputs[i]["outcome"], score(rows[i])) for i in indices]


def forecast(rows, indices):
    y = [inputs[i]["outcome"] for i in indices]
    s = [score(rows[i]) for i in indices]
    tally = decisions(rows, indices)
    return dict(n=len(y), points=sum(tally)/2, accuracy=mean(tally)/2,
                concordance=concordance(y, s))


def compare(a, b, positions, resolved):
    different = [i for i in positions if a[i]["best"] != b[i]["best"]]
    x, y = decisions(a, resolved), decisions(b, resolved)
    delta = [v-u for u, v in zip(x, y, strict=True)]
    return dict(changed=len(different), lost=delta.count(-2), partial_loss=delta.count(-1),
                gained=delta.count(2), partial_gain=delta.count(1), difference=mean(delta)/2)


result = {}
for stage in (40, 100):
    all_ids = [i for i, x in enumerate(inputs) if x["stage"] == stage]
    selected = [i for i in all_ids if inputs[i]["outcome"] is not None
                and inputs[i]["status"] not in ("timeout", "outoftime")]
    even = [i for i in selected if abs(inputs[i]["rating"] - inputs[i]["opponent"]) <= 100]
    top = [i for i in all_ids if inputs[i]["rating"] >= 2000]
    stats = {}
    for k, rows in runs.items():
        stats[k] = dict(depth=mean(rows[i]["depth"] for i in all_ids),
                        resolved=forecast(rows, selected), even=forecast(rows, even),
                        top_matches=sum(rows[i]["best"] == inputs[i]["move"] for i in top))
    pairs = {}
    for a, b in (("gen3-20000", "gen3-80000"), ("direct-20000", "direct-80000"),
                 ("trial-20000", "trial-80000"), ("direct-20000", "trial-20000"),
                 ("direct-80000", "trial-80000"), ("gen3-80000", "direct-80000")):
        pairs[f"{a}/{b}"] = compare(runs[a], runs[b], all_ids, selected)
    result[stage] = dict(n=len(all_ids), top=len(top), settings=stats, pairs=pairs)
print(json.dumps(result, indent=2))
