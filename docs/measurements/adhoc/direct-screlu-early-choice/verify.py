"""Cross-check the result from the saved branches, indexed by original pair and color."""

import json
import sys
from pathlib import Path

import numpy as np


def score(item, black):
    status = item["status"]
    if status == "ongoing":
        return 1, 1
    if status.startswith("draw "):
        return 1, 0
    token, color, _ = status.split()
    assert token == "win" and color in {"black", "white"}
    return 2 * int((color == "black") == black), 0


def check_close(x, value):
    np.testing.assert_allclose(x, value, rtol=0.0, atol=1e-12)


def read(d, early, report, policy):
    windows = json.loads((early / "window.json").read_bytes())
    labels = {"through": ["c", "u", "j", "g", "two", "other"], **policy["fixed"]}
    points = {(g, w): {} for g, labels_g in labels.items() for w in labels_g}
    first = {w: {} for w in labels["through"]}
    nplies = {t: 0 for t in points}
    pairs = {}
    for i, (c, g) in enumerate(zip(windows["c"], windows["g"], strict=True)):
        assert (c["slot"], c["row"]) == (g["slot"], g["row"])
        name, n, which, source = c["key"][:4]
        assert [name, n, which, source] == g["key"][:4]
        assert 2 * (n - 1) + which - 1 == g["row"]
        assert (n, which) not in pairs and source == "60"
        pairs[n, which] = i
        black = which == 2
        assert g["side"] == c["side"] == int(not black)
        prefix = 60 + int(not black)
        assert g["moves"][:prefix] == c["moves"][:prefix]
        for group, w in points:
            if group == "through":
                if w == "c" or w == "g":
                    index, folder = g["slot"], early / "both"
                else:
                    index, folder = i, d / "through"
                tag = w
            else:
                index, folder = i, d / "fixed"
                tag = w + group
            item = json.loads((folder / f"{index:04d}-{tag}.json").read_bytes())
            assert item["key"] == [name, n, which, "60"] and item["nodes"] == 20000
            assert item["label"] == tag
            seq = item["moves"]
            target = first[w].setdefault((n, which), seq[0])
            assert target == seq[0]
            p, cutoff = score(item, black)
            assert prefix + len(seq) <= 4096
            if cutoff:
                assert prefix + len(seq) == 4096
            points[group, w][n, which] = (p, cutoff)
            nplies[group, w] += len(seq)
    assert len(pairs) == 343
    for (group, w), values in points.items():
        rates = report["rates"][group][w]
        counts = [0, 0, 0, 0]
        for value, cutoff in values.values():
            counts[3 if cutoff else (1, 2, 0)[value]] += 1
        assert counts == rates["outcomes"]
        assert nplies[group, w] == rates["moves"]
        check_close((counts[0] + 0.5 * sum(counts[2:])) / 343, rates["mean"])
    return points, first, pairs


def verify(report, points, first, pairs):
    indices = np.random.default_rng(1).integers(0, 200, size=(20000, 200))
    totals = np.zeros(200, dtype=np.int16)
    for k, _ in pairs:
        totals[k - 1] += 1
    assert np.bincount(totals).tolist() == [21, 15, 164]
    size = np.sum(totals[indices], axis=1)
    checks = 0
    for category in ("contrasts", "changes"):
        for group, row in report[category].items():
            for name, observed in row.items():
                if name == "joint":
                    left, right = ["c", "u"], ["two", "other"]
                else:
                    a, b = name.split("-")
                    left, right = [a], [b]
                    if category == "contrasts":
                        same = sum(first[a][x] == first[b][x] for x in pairs)
                        assert observed["same_first"] == same
                add = [points[group, w] for w in left]
                sub = [points[group, w] for w in right]
                if category == "changes":
                    add.extend(points["cg", w] for w in right)
                    sub.extend(points["cg", w] for w in left)
                effect = np.zeros(200, dtype=np.int16)
                lo, hi = 0, 0
                movement = [0, 0, 0]
                for key in pairs:
                    x = sum(a[key][0] for a in add) - sum(b[key][0] for b in sub)
                    extreme = sum(a[key][1] for a in add + sub)
                    movement[0 if x > 0 else 2 if x < 0 else 1] += 1
                    effect[key[0] - 1] += x
                    lo += x - extreme
                    hi += x + extreme
                check_close(effect.sum() / 686, observed["effect"])
                assert observed["up_equal_down"] == movement
                check_close([lo / 686, hi / 686], observed["bounds"])
                sample = effect[indices].sum(1) / (2 * size)
                check_close(np.percentile(sample, [2.5, 97.5]), observed["interval"])
                check_close(np.percentile(sample, [5 / 6, 100 - 5 / 6]), observed["family"])
                checks += 1
    return checks


def main(d, early):
    assert __debug__
    design = json.loads((d / "design.json").read_bytes())
    report = json.loads((d / "result.json").read_bytes())
    points, first, pairs = read(d, early, report, design)
    count = verify(report, points, first, pairs)
    print(f"Verified {len(points)} branches, {len(points) * len(pairs)} games and {count} contrasts.")


if __name__ == "__main__":
    main(*map(Path, sys.argv[1:]))
