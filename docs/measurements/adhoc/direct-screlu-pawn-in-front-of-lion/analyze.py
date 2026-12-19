"""Compare the opening choices, win scores, and activity of the original lion."""

from collections import Counter
from math import sqrt
from pathlib import Path
from statistics import mean, stdev
import json
import re
import sys

HERE = Path(__file__).resolve().parent


def sample(v):
    n = len(v)
    if not n:
        return {"n": 0}
    result = dict(n=n, mean=mean(v))
    if n > 1:
        spread = 1.96 * stdev(v) / sqrt(n)
        result["ci"] = [result["mean"] - spread, result["mean"] + spread]
    return result


def choices(rows, plan):
    out = {
        k: [[int(row[k][i][0] == row["push"]) for row in rows] for i in [0, 1]]
        for k in plan["networks"]
    }
    counts = {k: list(map(sum, v)) for k, v in out.items()}
    diffs = {}
    for a, b in [("C", "U"), ("C", "G"), ("T", "U"), ("C", "O"), ("O", "U")]:
        diffs[a + "-" + b] = [
            sample([x - y for x, y in zip(p, q, strict=True)])
            for p, q in zip(out[a], out[b], strict=True)
        ]
    return dict(counts=counts, diffs=diffs, by_group=dict(Counter(r["group"] for r in rows)))


def path(move):
    return re.findall(r"\d+[a-l]", move)


def activity(r, moves):
    # A square holds an identifier for the original piece even after promotion.
    pos = {
        str(x) + chr(y + 97): str(x) + chr(y + 97)
        for y in range(12)
        for x in range(1, 13)
        if y in (0, 2, 3, 8, 9, 11)
        or y in (1, 10)
        and x not in (2, 4, 9, 11)
        or y in (4, 7)
        and x in (4, 9)
    }
    assert len(pos) == 92
    lion = r["lion"]
    events = dict(moved=0, captured=0, lost=0, moves=0, victims=0)
    opening = len(r["opening"])
    for i, m in enumerate((r["opening"] + moves)[:100]):
        src, *targets = path(m)
        if i == opening:
            assert pos[lion] == lion
        piece = pos.pop(src)
        if piece == lion:
            assert i >= opening and i % 2 == opening % 2
            events["moved"] = 1
            events["moves"] += 1
        for s in targets:
            if s not in pos:
                continue
            victim = pos.pop(s)
            if victim == lion:
                assert i > opening and i % 2 != opening % 2
                events["lost"] = 1
            if piece == lion:
                events["captured"] = 1
                events["victims"] += 1
        pos[targets[-1]] = piece
    return events


def load_case(d, tag, n, r, key):
    g = json.loads((d / f"{tag}-{n:03d}-{key}.json").read_bytes())
    assert g["n"] == n and g["key"] == key and g["tag"] == tag
    assert g["opening"] == r["opening"]
    assert g["moves"][0] == (r["push"] if key == "push" else r["G"][0][0])
    outcome = g["status"].split()
    turns = len(g["moves"]) + len(r["opening"])
    who = ("black", "white")[len(r["opening"]) % 2]
    if outcome == ["ongoing"]:
        assert turns == 4096
        score = None
    elif outcome[0] == "draw":
        score = 0.5
    else:
        assert outcome[0] == "win" and outcome[1] in ["black", "white"]
        score = int(outcome[1] == who)
    assert turns <= 4096
    metrics = activity(r, g["moves"])
    metrics.update(
        early=int(turns < 100),
        replies=len(g["moves"]) - 1,
        interruptions=len(g["depth_zero"]) if "depth_zero" in g else 0,
    )
    return score, metrics


def effects(pairs):
    wdl = []
    for j in (0, 1):
        scores = Counter(p[0][j] for p in pairs if p[1])
        wdl.append([scores[t] for t in [1, 0.5, 0, None]])
    diffs = [y - x for (x, y), _ in pairs if x is not None and y is not None]
    low = high = 0
    for (x, y), _ in pairs:
        low += (y if y is not None else 0) - (x if x is not None else 1)
        high += (y if y is not None else 1) - (x if x is not None else 0)
    return dict(
        total=len(pairs),
        changed=sum(bool(m) for _, m in pairs),
        wdl=wdl,
        delta=sample(diffs),
        better=sum(t > 0 for t in diffs),
        worse=sum(t < 0 for t in diffs),
        bounds=[low / len(pairs), high / len(pairs)],
    )


def analyze(rows, d, tag):
    pairs = []
    for n, r in enumerate(rows, 1):
        if r["G"][0][0] == r["push"]:
            pairs.append(((0, 0), ()))
        else:
            pair = [load_case(d, tag, n, r, k) for k in ["actual", "push"]]
            pairs.append(tuple(zip(*pair, strict=True)))
    metrics = [m for _, m in pairs if m]
    assert len(list(d.glob(tag + "-*.json"))) == len(metrics) * 2
    result = effects(pairs)
    subset = [p for p, r in zip(pairs, rows, strict=True) if r["C"][1][0] == r["push"]]
    if subset:
        result["chosen_by_c"] = effects(subset)
    result["activity"] = {}
    for k in metrics[0][0]:
        v = [(a[k], b[k]) for a, b in metrics]
        result["activity"][k] = dict(
            totals=list(map(sum, zip(*v, strict=True))), delta=sample([y - x for x, y in v])
        )
    return result


def main(source, d, count):
    plan = json.loads((HERE / "design.json").read_bytes())
    assert 0 <= count <= 2
    rows = list(map(json.loads, source.read_bytes().splitlines()))
    result = choices(rows, plan)
    for tag in plan["order"][:count]:
        result[tag] = analyze(rows, d, tag)
    print(json.dumps(result, indent=2, allow_nan=False))


if __name__ == "__main__":
    source, d, n = sys.argv[1:]
    main(Path(source), Path(d), int(n))
