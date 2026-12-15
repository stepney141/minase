"""Estimate exposure differences and conditional score gaps by opening."""

import json
import sys
from pathlib import Path

import numpy as np


def indicators(row, rays, second):
    raw = [p for p in rays if p[0] == second]
    assert len(raw) == 10

    def flags(k):
        pcs = [p for p in raw if p[1] in k]
        return [int(any(p[-1][j] >= 20 for p in pcs)) for j in (0, 1, 2)]

    won = row["outcome"]
    if won["kind"] == "adjudicated_draw":
        score = 0.5
    elif won["kind"] == "adjudicated_win":
        score = float((won["winner"] == row["candidate"]) != second)
    else:
        assert not row["valid"] and won["kind"] == "cutoff"
        score = -1
    use = bool(row["valid"] and row["plies"] >= 100)
    return (flags("rb") + flags("r") + flags("b") + flags("o"), use, score)


def summaries(folder, name, second, w):
    rows = [json.loads(line) for line in (folder / (name + ".jsonl")).open()]
    rays = [json.loads(line) for line in (folder / (name + ".rays.jsonl")).open()]
    values = [indicators(x, y, second) for x, y in zip(rows, rays, strict=True)]
    exposure, used, scores = map(np.array, zip(*values, strict=True))
    n = len(rows) // 2
    assert used.shape == (2 * n,) and w.shape[1] == n
    probs = w @ exposure.reshape(n, 2, -1).sum(axis=1) / (2 * n)
    inactive = exposure[:, 2].astype(bool)
    samples = []
    all_scores = []
    for take in (inactive, ~inactive):
        mask = used & take
        all_scores.append([int((scores[mask] == x).sum()) for x in (1, 0, 0.5)])
        count = w @ mask.reshape(n, 2).sum(axis=1)
        if np.any(count == 0):
            raise ValueError("missing conditional group")
        samples.append((w @ (mask * scores).reshape(n, 2).sum(axis=1)) / count)
    return (
        np.column_stack([probs, samples[0] - samples[1]]),
        all_scores,
        [(r["opening"], r["candidate"]) for r in rows],
    )


def summarize(a):
    keys = [
        k + "_" + test
        for k in ("either", "rook", "bishop", "kirin")
        for test in ("blocked", "covered", "inactive")
    ] + ["score"]
    return dict(
        zip(
            keys,
            np.column_stack([a[0], np.percentile(a[1:], [2.5, 97.5], axis=0).T]).tolist(),
            strict=True,
        )
    )


def compare(folder, x, y):
    n = json.loads((folder / (x + ".json")).read_bytes())["n"] // 2
    rng = np.random.default_rng(1)
    w = np.vstack(
        [np.ones(n)] + [np.bincount(rng.integers(0, n, n), minlength=n) for _ in range(10000)]
    )
    a, c, openings = summaries(folder, x, False, w)
    b, d, others = summaries(folder, y, x == y, w)
    assert openings == others
    result = dict(
        matches=[x, y], n=n, a=summarize(a), b=summarize(b), difference=summarize(a - b), wld=[c, d]
    )
    with (folder / (x + "=" + y + ".impact.json")).open("x") as f:
        json.dump(result, f, indent=2, allow_nan=False)
    print(x, y, flush=True)


if __name__ == "__main__":
    for key in sys.argv[2:]:
        compare(Path(sys.argv[1]), *key.split("="))
