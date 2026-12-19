"""Recompute selected probabilities directly by comparing each winner to each loser."""

import json
import runpy
import sys
from collections import Counter
from pathlib import Path

import numpy as np


def probability(w, l):
    diff = np.array(w)[:, None] - np.array(l)
    return (np.sign(diff) + 1) * 0.5


def verify(d, legacy):
    results = json.loads((d / "result.json").read_bytes())["results"]
    coeff = json.loads((d / "study.json").read_bytes())["teacher"]
    raw = runpy.run_path(str(legacy))
    scale = round(1e6 * coeff["g"] / coeff["u"])
    first = {}
    check = Counter()
    byop = {k: [[], []] for k in results}
    with (d / "targets.jsonl").open() as targets, (d / "scores.jsonl").open() as values:
        for line, scores in zip(targets, values, strict=True):
            q, e = json.loads(line), json.loads(scores)
            name, n, game, stop = q["key"]
            assert q["key"] == e["key"]
            board = e["state"].split(" board ")[1].split()[0]
            assert len(list(raw["pieces"](board))) == q["size"]
            assert len(q["moves"]) % 2 == q["side"] == 2 - game
            if stop in ("60", "120"):
                assert len(q["moves"]) == int(stop) + q["side"]
            if stop == "pieces":
                assert q["size"] <= 60
            f = e["values"]
            u, c = (f[k]["linear"] + f[k]["nonlinear"] for k in ["u", "c"])
            assert u == f["u"]["evaluation"] and c == f["c"]["evaluation"]
            g = int((f["g"]["psqt"] + f["g"]["dense"]) / 11)
            assert g == f["g"]["evaluation"]
            row = (n, g, c - u, g * 1000000 + scale * (c - u), c, u)
            names = {name + "-" + stop: q["score"]}
            if name == "gc3":
                for k in ["j", "v"]:
                    names[name + "-" + stop + "-" + k] = q["scores"][k]
            for key, score in names.items():
                check[key] += 1
                if score != 0.5:
                    byop[key][int(score)].append(row)
                    if key == "rjg-60":
                        first[(n, game)] = score, row[3]
    for k, r in results.items():
        loss, win = byop[k]
        assert [len(loss), len(win), check[k]] == [
            r["losses"],
            r["wins"],
            r["selected"],
        ]
        if not win or not loss:
            assert "auc" not in r
            continue
        W, L = np.array(win).T, np.array(loss).T
        for i, tag in enumerate(["g", "d", "g+", "c", "u"], 1):
            p = probability(W[i], L[i])
            assert abs(r["auc"][tag] - p.mean()) < 1e-14
    r = results["rjg-60"]
    direct = []
    for op in range(1, 201):
        if (op, 1) in first and (op, 2) in first:
            (a, x), (b, y) = first[op, 1], first[op, 2]
            if a != b:
                direct.append((1 + np.sign((a - b) * (x - y))) / 2)
    assert len(direct) == r["matched"]["pairs"]
    assert abs(np.mean(direct) - r["matched"]["auc"]["g+"]) < 1e-14
    loss, win = byop["rjg-60"]
    W, L = np.array(win).T, np.array(loss).T
    signed = probability(W[3], L[3]) - probability(W[1], L[1])
    # Compute bootstrap gains with bilinear forms on whole-opening weights.
    samples = np.random.default_rng(1).multinomial(200, np.full(200, 0.005), 10000)
    w, l = samples[:, W[0] - 1].astype(float), samples[:, L[0] - 1].astype(float)
    top = ((w @ signed) * l).sum(axis=1)
    both = w.sum(axis=1) * l.sum(axis=1)
    est = r["contrasts"]["g+/g"]
    assert (
        np.max(abs(np.quantile(top / both, [0.025, 0.975]) - est["interval"])) < 1e-13
    )
    assert np.max(abs(signed.mean() - est["point"])) < 1e-13
    print(check.total(), len(results), len(direct), signed.mean(), est["interval"])


if __name__ == "__main__":
    verify(*map(Path, sys.argv[1:]))
