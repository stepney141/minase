"""Cross-check every difference with integer half-points by original pair and color."""

import json
import runpy
import sys
from pathlib import Path

import numpy as np


def check_points(points, report, terms, primary):
    assert set(report["contrasts"]) == terms.keys()
    assert primary <= terms.keys()
    n = np.zeros(200, dtype=np.int16)
    for index, _ in points:
        n[index - 1] += 1
    assert np.bincount(n).tolist() == [21, 15, 164]
    draw = np.random.default_rng(1).integers(0, 200, size=(20000, 200))
    size = n[draw].sum(1)
    for label, (add, sub) in terms.items():
        assert not set(add) & set(sub)
        row = report["contrasts"][label]
        factor = 2 if label.startswith("rival_") else 1
        diffs = np.zeros(200, dtype=np.int16)
        changes = [0, 0, 0]
        cap = 0
        for (index, _), games in points.items():
            delta = sum(games[k][0] for k in add) - sum(games[k][0] for k in sub)
            cap += sum(games[k][1] for k in add + sub)
            diffs[index - 1] += delta
            changes[0 if delta > 0 else 2 if delta < 0 else 1] += 1
        assert row["up_equal_down"] == changes
        samples = diffs[draw].sum(1) / (size * 2 * factor)
        expected = {
            "effect": diffs.sum() / (686 * factor),
            "bounds": (diffs.sum() + np.array([-cap, cap])) / (686 * factor),
            "interval": np.percentile(samples, [2.5, 97.5]),
        }
        if label in primary:
            expected["family"] = np.percentile(samples, [1.25, 98.75])
        assert set(row) == set(expected) | {"up_equal_down"}
        for key, val in expected.items():
            np.testing.assert_allclose(
                row[key], val, rtol=0, atol=1e-12, err_msg=label + " " + key
            )


def verify_scores(points, rates):
    for label, row in rates.items():
        counts = [0, 0, 0, 0]
        for scores in points.values():
            half, cap = scores[label]
            counts[3 if cap else (1, 2, 0)[half]] += 1
        assert counts == row["outcomes"] and sum(counts) == 343
        assert (counts[0] + 0.5 * sum(counts[2:])) / 343 == row["mean"]


def effects():
    labels = [
        "gcgg-gccc",
        "ccgg-cccc",
        "gcgg-gcgc",
        "gccg-gccc",
        "ccgg-ccgc",
        "cccg-cccc",
        "ccgg-gcgg",
        "cccg-gccg",
        "ccgc-gcgc",
        "cccc-gccc",
    ]
    tables = {k: ([k[:4]], [k[-4:]]) for k in labels}
    tables["rival_gc"] = (["gcgg", "gccg"], ["gcgc", "gccc"])
    tables["rival_cc"] = (["ccgg", "cccg"], ["ccgc", "cccc"])
    tables["rival_change"] = (
        ["ccgg", "cccg", "gcgc", "gccc"],
        ["gcgg", "gccg", "ccgc", "cccc"],
    )
    tables["joint_g"] = (["cccg", "gcgg"], ["gccg", "ccgg"])
    tables["joint_c"] = (["cccc", "gcgc"], ["gccc", "ccgc"])
    tables["joint_change"] = (
        ["cccg", "gcgg", "gccc", "ccgc"],
        ["gccg", "ccgg", "cccc", "gcgc"],
    )
    return tables


def main(d, ec, early):
    assert __debug__
    score = runpy.run_path(str(ec / "verify.py"))["score"]
    windows = json.loads((early / "window.json").read_bytes())
    report = json.loads((d / "result.json").read_bytes())
    points = {}
    labels = {x + "c" + y + z for x in "cg" for y in "cg" for z in "cg"}
    assert set(report["rates"]) == labels
    turns = {k: 0 for k in labels}
    zero = turns.copy()
    for i, (c, g) in enumerate(zip(windows["c"], windows["g"], strict=True)):
        name, index, which, stage = c["key"][:4]
        assert g["key"][:4] == [name, index, which, "60"] and stage == "60"
        assert c["row"] == g["row"] == 2 * (index - 1) + which - 1
        assert (index, which) not in points and which in {1, 2}
        moves = {}
        games = points[index, which] = {}
        stop = 120 + int(which == 1)
        for k in labels:
            case = [name, index, which, stage]
            old = k[-1] == "c"
            if old:
                root, tag = ec / "fixed", k[:3]
            else:
                root, tag = d / k[0], k[2]
                case.extend([k[0], "120"])
            item = json.loads((root / f"{i:04d}-{tag}.json").read_bytes())
            assert (
                item["key"] == case and item["label"] == tag and item["nodes"] == 20000
            )
            seq = item["moves"]
            if old:
                assert item["stop"] == stop and item["source"] in {"reused", "new"}
                assert moves.setdefault(k[0], seq[:60]) == seq[:60]
                seq = seq[60:]
            count = len(seq)
            assert count and stop + count <= 4096
            games[k] = score(item, which == 2)
            if games[k][1]:
                assert stop + count == 4096
            turns[k] += count
            if "depth_zero" in item:
                zero[k] += sum(x > stop for x in item["depth_zero"])
    verify_scores(points, report["rates"])
    for k, v in report["rates"].items():
        assert (turns[k], zero[k]) == (v["moves"], v["zero"])
    check_points(points, report, effects(), {"gcgg-gccc", "ccgg-gcgg"})
    print(
        len(labels) * len(points),
        "games,",
        sum(turns.values()),
        "plies after the restart,",
        len(effects()),
        "contrasts",
    )


if __name__ == "__main__":
    main(*map(Path, sys.argv[1:]))
