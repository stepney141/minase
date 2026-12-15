"""Compute pair-bootstrap intervals for movement and score, keeping matched openings."""

import json
import sys
from pathlib import Path

import numpy as np


def subset(g, role):
    pieces = g[role]
    items = []
    for k in "rb":
        v = [p for p in pieces.values() if p["kind"] == k]
        assert len(v) == 2
        blocked = []
        for p in v:
            s = "".join("0" if u == 0 else "*" for u in p["destinations"][:40])
            if "0" * 20 in s:
                blocked.append(p["file"])
        taken = [p["file"] for p in v if p["taken"] is not None and p["taken"] <= 100]
        items.append((blocked, taken))
    (br, tr), (bb, tb) = items
    any_stuck = bool(br or bb)
    same = bool(set(br) & set(bb))
    lost = g["outcome"]["kind"] == "adjudicated_win" and (
        g["outcome"]["winner"] == g["candidate"]
    ) != (role == "first")
    score = 0.5 if g["outcome"]["kind"] == "adjudicated_draw" else float(not lost)
    eligible = g["plies"] >= 100 and g["valid"]
    return [
        bool(br),
        bool(bb),
        any_stuck,
        same,
        any(f != u for f in br for u in tr),
        bool(tr),
        bool(tb),
        eligible and any_stuck,
        eligible and not any_stuck,
        score if eligible and any_stuck else 0.0,
        score if eligible and not any_stuck else 0.0,
    ]


def facts(v, w):
    base = w @ v
    groups = base[:, 7:9]
    if not (groups > 0).all():
        raise ValueError("empty outcome group")
    change = base[:, 9] / groups[:, 0] - base[:, 10] / groups[:, 1]
    metric = base[:, :7] / (2 * len(v))
    return np.c_[metric, change]


def report(a):
    rows = np.column_stack([a[0], np.percentile(a[1:], (2.5, 97.5), axis=0).T])
    return dict(
        zip(
            (
                "rook",
                "bishop",
                "either",
                "same_file",
                "one_rook_blocked_other_taken",
                "rook_taken",
                "bishop_taken",
                "score",
            ),
            rows.tolist(),
            strict=True,
        )
    )


def load(source, name, who):
    records = [json.loads(line) for line in (source / (name + ".jsonl")).read_bytes().splitlines()]
    run = json.loads(Path("data/matches", name, "invocations.json").read_bytes())
    assert {r["target_pairs"] * 2 for r in run} == {len(records)}
    assert all((x["pair"], x["game"]) == (i // 2 + 1, i % 2 + 1) for i, x in enumerate(records))
    matrix = np.array([subset(g, who) for g in records], dtype=float).reshape(-1, 2, 11).sum(axis=1)
    return matrix, [(g["opening"], g["candidate"]) for g in records]


def compare(source, one, two):
    r = load(source, one, "first")
    s = load(source, two, "second" if one == two else "first")
    assert r[1] == s[1]
    n = len(r[0])
    rng = np.random.default_rng(1)
    weights = np.vstack(
        [np.ones(n)] + [np.bincount(rng.integers(0, n, n), minlength=n) for _ in range(10000)]
    )
    a, b = [facts(data[0], weights) for data in (r, s)]
    return dict(matches=[one, two], n=n, a=report(a), b=report(b), difference=report(a - b))


if __name__ == "__main__":
    source = Path(sys.argv[1])
    for request in sys.argv[2:]:
        one, two = request.split("=")
        out = compare(source, one, two)
        with (source / (request + ".json")).open("x") as dest:
            json.dump(out, dest, allow_nan=False, indent=2)
        print(request, flush=True)
