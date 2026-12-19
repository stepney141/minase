"""Check whether two scores against a common opponent predict a direct score."""

import json
import runpy
import sys
from math import sqrt
from pathlib import Path
from statistics import NormalDist, mean, stdev


def read(path):
    return json.loads(path.read_bytes())


def contrasts(spec, labels):
    assert len(labels) == 21 and len(set(map(tuple, labels.values()))) == len(labels)
    ids = {tuple(v): key for key, v in labels.items()}
    used = set()
    output = {}
    for tag in spec["pairs"]:
        a, b = tag
        output[tag] = []
        for i in range(2):
            x, y = spec["models"][a][i], spec["models"][b][i]
            if x == y:
                assert tag == "ME" and i == 1
                continue
            triple = [ids[(x, y)], ids[(x, "c")], ids[(y, "c")]]
            used.update(triple)
            output[tag].append(triple)
    assert len(output) == 7 and set(labels) - used == {"gzmiddle1", "gzmiddle2"}
    return output


def fitted(x, y):
    assert 0 < x < 1 and 0 < y < 1
    return x * (1 - y) / (x * (1 - y) + y * (1 - x))


def sample(indices, scores, triples):
    tags = {key for row in triples for key in row}
    kept = [i for i in indices if all(None not in scores[k][i] for k in tags)]
    n = len(kept)
    assert n >= 2 and len(set(indices)) == len(indices)
    totals = {k: sum(sum(scores[k][i]) for i in kept) for k in tags}

    def full(bound):
        values = []
        for triple in triples:
            rates = []
            for j, k in enumerate(triple):
                # The contrast grows with direct wins and wins of B over C.
                missing = int(2 * (bound if j != 1 else 1 - bound))
                games = [x for i in indices for x in scores[k][i]]
                rates.append(
                    sum(missing if x is None else x for x in games) / (4 * len(indices))
                )
            values.append(rates[0] - fitted(rates[1], rates[2]))
        return mean(values)

    def summary(rates):
        rows = []
        for direct, a, b in triples:
            x, y, z = rates[direct], rates[a], rates[b]
            estimate = fitted(y, z)
            rows.append([x, y, z, estimate, x - estimate])
        return rows, [mean(v) for v in zip(*rows, strict=True)]

    seeds, aggregate = summary({k: totals[k] / (4 * n) for k in tags})
    omitted = []
    for i in kept:
        rates = {k: (totals[k] - sum(scores[k][i])) / (4 * (n - 1)) for k in tags}
        omitted.append(summary(rates)[1][-1])
    se = (n - 1) * stdev(omitted) / sqrt(n)
    radius = NormalDist().inv_cdf(1 - 0.025 / 7) * se
    delta = aggregate[-1]
    return {
        "excluded": [i + 1 for i in indices if i not in kept],
        "n": n,
        "seeds": seeds,
        "averages": aggregate,
        "interval": [delta - radius, delta + radius],
        "bounds": [full(0), full(1)],
    }


def analyze(spec, labels, scores, trimmed):
    assert set(scores) == set(labels) and len(trimmed) == 170
    assert all(len(v) == 200 for v in scores.values())
    for games in scores.values():
        assert all(len(pair) == 2 and set(pair) <= {0, 1, 2, None} for pair in games)
    assert sorted(set(trimmed)) == trimmed and 0 <= min(trimmed) <= max(trimmed) < 200
    comparisons = contrasts(spec, labels)
    return {
        mode: {k: sample(indices, scores, rows) for k, rows in comparisons.items()}
        for mode, indices in (("all", range(200)), ("trimmed", trimmed))
    }


def study(base, openings):
    spec = read(Path(__file__).with_name("design.json"))
    initial = base / "direct-screlu-gen3-checkpoint-games"
    extra = base / "direct-screlu-gen3-crossed-schedules"
    reference = base / "direct-screlu-gen3-reference"
    join = runpy.run_path(str(extra / "compare.py"))["joined"]
    plan = join(
        join(read(initial / "combined.json"), read(extra / "combined.json")),
        read(reference / "combined.json"),
    )
    check = runpy.run_path(
        str(base / "direct-screlu-integrated-vs-v360-nodes20000/depths.py")
    )["check"]
    point = runpy.run_path(str(base / "direct-screlu-combined-vs-v350-stc/fixed.py"))[
        "point"
    ]
    scores = runpy.run_path(str(initial / "compare.py"))["collect"](plan, check, point)
    kept = runpy.run_path(str(initial / "starts.py"))["select"](openings, plan)
    return analyze(spec, plan["labels"], scores, kept)


if __name__ == "__main__":
    assert __debug__ and len(sys.argv) == 3
    print(json.dumps(study(*map(Path, sys.argv[1:])), allow_nan=False, indent=2))
