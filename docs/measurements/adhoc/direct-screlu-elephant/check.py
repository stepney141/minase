"""Cross-check scores and track the original elephants directly from the moves."""

import json
import runpy
import sys
from pathlib import Path

import numpy as np


def track(api, moves):
    loc = {
        owner: sq
        for sq, (piece, owner, _) in api["parse_board"](api["START"]).items()
        if piece == "e"
    }
    assert len(loc) == 2
    promoted = set()
    for ply, move in enumerate(moves):
        squares = [(int(f), api["RANKS"].index(r)) for f, r in api["SQ"].findall(move)]
        side = ply % 2
        if side in loc and loc[side] == squares[0]:
            loc[side] = squares[-1]
            if move.endswith("+"):
                promoted.add(side)
        rival = 1 - side
        if rival in loc and loc[rival] in squares[1:]:
            del loc[rival]
    answer = ["missing", "missing"]
    for side, square in loc.items():
        answer[side] = (
            "prince" if side in promoted else api["owner_square"](side, *square)[1]
        )
    return answer


def verify(report, values, limits, numbers):
    # Columns are U, UE, CE, C, measured in units of half a point.
    vectors = {
        "total": [-2, 0, 0, 2],
        "e_u": [-2, 2, 0, 0],
        "e_c": [0, 0, -2, 2],
        "rest_u": [-2, 0, 2, 0],
        "rest_c": [0, -2, 0, 2],
        "elephant": [-1, 1, -1, 1],
        "rest": [-1, -1, 1, 1],
        "interaction": [2, -2, -2, 2],
    }
    index = np.array(numbers) - 1
    repeats = np.random.default_rng(1).integers(0, 200, size=(20000, 200))
    sizes = np.bincount(index, minlength=200)
    assert np.bincount(sizes).tolist() == [21, 15, 164]
    amount = sizes[repeats].sum(1)
    for key in ("contrasts", "advanced"):
        assert report[key].keys() == vectors.keys()
        for label, weights in vectors.items():
            observed = report[key][label]
            delta = np.asarray(values[key]) @ weights
            cap = (
                np.sum(np.asarray(limits) @ np.abs(weights))
                if key == "contrasts"
                else 0
            )
            totals = np.bincount(index, weights=delta, minlength=200)
            replicate = totals[repeats].sum(1) / (amount * 4)
            expected = {
                "effect": delta.sum() / (343 * 4),
                "interval": np.percentile(replicate, [2.5, 97.5]),
                "bounds": (delta.sum() + np.array([-cap, cap])) / (343 * 4),
                "up_equal_down": [sum(delta > 0), sum(delta == 0), sum(delta < 0)],
            }
            if key == "contrasts" and label in {"e_u", "e_c"}:
                expected["family"] = np.percentile(replicate, [1.25, 98.75])
            assert expected.keys() == observed.keys()
            for k, v in expected.items():
                np.testing.assert_allclose(
                    v, observed[k], rtol=0, atol=1e-12, err_msg=label + " " + k
                )


def main(d, ec, early, layout):
    assert __debug__
    api = runpy.run_path(str(layout))
    score = runpy.run_path(str(ec / "verify.py"))["score"]
    check = runpy.run_path(str(ec.parent / "handoff/check.py"))["verify_scores"]
    windows = json.loads((early / "window.json").read_bytes())["c"]
    report = json.loads((d / "result.json").read_bytes())
    rows = [json.loads(s) for s in (d / "positions.jsonl").read_bytes().splitlines()]
    labels = ["u", "ue", "ce", "c"]
    points = {}
    counts = {k: [[0] * 6 for _ in range(2)] for k in labels}
    values = {"contrasts": [], "advanced": []}
    caps = []
    for i, (row, game) in enumerate(zip(rows, windows, strict=True)):
        assert game["key"][:4] == row["key"]
        _, number, which, stage = row["key"]
        assert stage == "60" and which in {1, 2} and (number, which) not in points
        side = int(which == 1)
        assert side == row["side"] == game["side"]
        start = game["moves"][: 60 + side]
        block = points[number, which] = {}
        advanced = []
        for k in labels:
            if k == "c":
                folder, n = early / "both", game["slot"]
            elif k == "u":
                folder, n = ec / "through", i
            else:
                folder, n = d / "through", i
            item = json.loads((folder / f"{n:04d}-{k}.json").read_bytes())
            assert (
                item["key"] == row["key"]
                and item["label"] == k
                and item["nodes"] == 20000
            )
            path = item["moves"]
            assert item["status"] == row[k]["status"] and len(path) == row[k]["turns"]
            half, cut = block[k] = score(item, side == 0)
            assert half == row[k]["score"] * 2 and cut == row[k]["cutoff"]
            if cut:
                assert len(start) + len(path) == 4096
            pair = (
                track(api, start + path[:60]) if len(path) >= 60 else ["early", "early"]
            )
            observed = [pair[side], pair[1 - side]]
            assert observed == row[k]["position"]
            for r, y in enumerate(observed):
                if isinstance(y, int):
                    bucket = 0 if y == 1 else 1 if y < 5 else 2
                else:
                    bucket = {"missing": 3, "prince": 4, "early": 5}[y]
                counts[k][r][bucket] += 1
                if r == 0:
                    advanced.append(2 * int(bucket == 2))
        values["contrasts"].append([block[k][0] for k in labels])
        values["advanced"].append(advanced)
        caps.append([block[k][1] for k in labels])
    assert counts == report["ranks"]
    assert counts["c"][0] == [22, 93, 206, 22, 0, 0]
    assert counts["u"][0] == [210, 125, 7, 1, 0, 0]
    check(points, report["rates"])
    verify(report, values, caps, [n for n, _ in points])
    print(
        len(points) * 4, "games and", 2 * len(report["contrasts"]), "contrasts verified"
    )


if __name__ == "__main__":
    main(*map(Path, sys.argv[1:]))
