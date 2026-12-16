"""Paired summaries of the short lines. Resample both colors and times together."""

import json
import sys
from collections import Counter
from pathlib import Path

import numpy as np

LABELS = "gcjv"
PAIRS = ("gc", "vj", "jg")


def sample(row, label, stop):
    many = stop == "quiet"
    moves = row[label]["long"] if many else row[label]["line"][:stop]
    if any(m["terminal"] or m["royal"] for m in moves):
        return None
    if not many:
        assert len(moves) == stop
    return np.array(
        [
            int(moves[0]["captures"] > 0),
            int(moves[0]["recapture"]),
            moves[-1]["material"],
            moves[-1]["near"],
        ]
    )


def comparison(rows, a, b, stop, draws):
    together = []
    for r in rows:
        u, v = sample(r, a, stop), sample(r, b, stop)
        if u is not None and v is not None:
            together.append((r["key"][1] - 1, u, v))
    if not together:
        return {"n": 0}
    ids, left, right = map(np.asarray, zip(*together, strict=True))
    delta = left - right
    by_pair = np.zeros((200, 4))
    np.add.at(by_pair, ids, delta)
    counts = np.bincount(ids, minlength=200)
    denom = draws @ counts
    assert np.all(denom > 0)
    estimates = (draws @ by_pair) / denom[:, None]
    diff = delta.mean(axis=0)
    assert np.allclose(diff, left.mean(axis=0) - right.mean(axis=0))
    return {
        "n": len(together),
        "openings": int(np.count_nonzero(counts)),
        "totals": {a: left.sum(axis=0).tolist(), b: right.sum(axis=0).tolist()},
        "difference": np.column_stack(
            (diff, *np.quantile(estimates, [0.025, 0.975], axis=0))
        ).tolist(),
    }


def summary(rows, draws, observed):
    pairs = {}
    for a, b in PAIRS:
        measures = {
            "one": comparison(rows, a, b, 1, draws),
            "two": comparison(rows, a, b, 2, draws),
        }
        if observed and a + b == "gc":
            measures["quiet"] = comparison(rows, a, b, "quiet", draws)
        measures["same"] = sum(r[a]["best"] == r[b]["best"] for r in rows)
        pairs[a + b] = measures
    counts = {}
    for w in LABELS:
        probes = [r[w]["line"] for r in rows]
        d = {
            "matches_actual": sum(r[w]["best"] == r["original"] for r in rows),
            "capture": sum(p[0]["captures"] > 0 for p in probes),
            "recapture": sum(p[0]["recapture"] for p in probes),
            "one_excluded": sum(sample(r, w, 1) is None for r in rows),
            "two_excluded": sum(sample(r, w, 2) is None for r in rows),
            "terminal": sum(p[-1]["terminal"] for p in probes),
            "royal": sum(m["royal"] for p in probes for m in p),
            "crowned": sum(m["prince"] for p in probes for m in p),
        }
        if observed and w in ("g", "c"):
            longer = [r[w]["long"] for r in rows]
            d.update(
                {
                    "mismatch": sum(not r[w]["agreement"][0] for r in rows),
                    "mismatch_line": sum(not all(r[w]["agreement"]) for r in rows),
                    "reply": sum(len(r[w]["agreement"]) == 2 for r in rows),
                    "long_excluded": sum(sample(r, w, "quiet") is None for r in rows),
                    "long_terminal": sum(p[-1]["terminal"] for p in longer),
                    "long_royal": sum(m["royal"] for p in longer for m in p),
                    "long_crowned": sum(m["prince"] for p in longer for m in p),
                    "stop": dict(Counter(len(p) for p in longer)),
                    "limit": sum(
                        len(p) == 20
                        and not p[-1]["terminal"]
                        and any(m["captures"] for m in p[-2:])
                        for p in longer
                    ),
                }
            )
        counts[w] = d
    return {
        "boards": len(rows),
        "openings": len({r["key"][1] for r in rows}),
        "after_capture": sum(r["prior"] > 0 for r in rows),
        "can_recapture": sum(r["options"] > 0 for r in rows),
        "after_royal": sum(r["prior_royal"] for r in rows),
        "after_prince": sum(r["prior_prince"] for r in rows),
        "counts": counts,
        "comparisons": pairs,
    }


def group(rows, observed):
    draws = np.random.default_rng(1).multinomial(200, [1 / 200] * 200, 10000)
    out = {}
    for name in ("all", "60", "120", "recapture", "other"):
        if name == "all":
            chosen = rows
        elif name in ("60", "120"):
            chosen = [r for r in rows if r["key"][3] == name]
        else:
            chosen = [r for r in rows if bool(r["options"]) == (name == "recapture")]
        out[name] = summary(chosen, draws, observed)
    assert out["recapture"]["boards"] + out["other"]["boards"] == len(rows)
    return out


def main(f):
    assert __debug__ and f.name in ("first.jsonl", "observed.jsonl")
    rows = list(map(json.loads, f.read_text().splitlines()))
    assert len({tuple(r["key"]) for r in rows}) == len(rows) == 587
    assert Counter(r["key"][3] for r in rows) == {"60": 343, "120": 244}
    for r in rows:
        assert 1 <= r["key"][1] <= 200 and r["key"][2] in (1, 2)
        assert not r["options"] or r["prior"] > 0
        answers = {}
        for w in LABELS:
            m = r[w]["best"]
            line = r[w]["line"]
            assert m == line[0]["move"] and line == answers.setdefault(m, line)
            assert not line[0]["recapture"] or r["options"] > 0
            assert len(line) == (1 if line[0]["terminal"] else 2)
    print(json.dumps(group(rows, f.name == "observed.jsonl"), allow_nan=False))


if __name__ == "__main__":
    main(Path(sys.argv[1]))
