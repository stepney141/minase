"""Decompose the change in the U-to-C correction between two continuations."""

import json
import runpy
import sys
from collections import Counter, defaultdict
from hashlib import sha256
from pathlib import Path

import numpy as np


def tables(measurements, old, archive):
    adhoc = measurements / "adhoc"
    code = runpy.run_path(
        str(adhoc / "direct-screlu-correction-and-piece-removal/source.py")
    )
    convert = runpy.run_path(
        str(
            measurements
            / "direct-screlu-evaluation/direct-screlu-evaluation-compatibility/convert.py"
        )
    )["convert"]
    meta = json.loads((archive / "early-choice/design.json").read_bytes())
    both = []
    for tag, name in (("u", "before"), ("c", "corrected")):
        data = (old / (name + ".bin")).read_bytes()
        assert sha256(convert(data)).hexdigest() == meta["weights"][tag]
        both.append(code["sections"](data))
    a, b = both
    assert [k for k in a if a[k] != b[k]] == ["linear_midgame"]
    shift = np.array(b["linear_midgame"]) - a["linear_midgame"]
    assert len(shift) == 13680 and np.count_nonzero(shift) == 6016
    assert not np.any(shift[13536:])
    mine, theirs = shift[:13536].reshape(2, 47, 12, 12)
    np.testing.assert_array_equal(mine, -theirs[:, ::-1])
    return runpy.run_path(
        str(adhoc / "direct-screlu-correction-by-piece/static.py")
    ), shift.tolist()


def score(row, library, parse, shift, zeros):
    board, side = row["board"], row["side"]
    here = parse(board)
    q = len(here) - 2
    assert 0 <= q <= 90
    # Use the owner of each piece for its orientation. Reverse the sign for an enemy.
    values = Counter()
    locations = []
    for file, rank, kind, black, promoted in here:
        mine = black == (side == 0)
        state = library["PROMOTED" if promoted else "BASE"][kind]
        y = 11 - rank if black else rank
        index = state * 144 + 12 * y + 12 - file
        sign = 1 if mine else -1
        code = ("self-" if mine else "enemy-") + ("+" if promoted else "") + kind
        values[code] += sign * int(shift[index])
        if kind == "E" and mine:
            locations.append((y + 1, promoted))
    assert len(locations) <= 1
    rec = {"board": board, "player": side}
    _, small, other = library["component"](parse, rec, "-", zeros, zeros, shift)
    assert q * sum(values.values()) == small + other
    c, u = (row["components"][arm] for arm in "cu")
    assert c["nonlinear"] == u["nonlinear"]
    observed = row["values"]["c"] - row["values"]["u"]
    assert observed == c["linear"] - u["linear"]
    assert abs(720 * observed - q * sum(values.values())) < 1440
    return q, values, observed, locations


def stats(raw, weights):
    names = sorted(raw)
    numbers = np.array([raw[k] for k in names]).T
    lo, hi = np.quantile(weights @ numbers, [0.025, 0.975], axis=0)
    return dict(
        zip(names, np.stack([numbers.mean(0), lo, hi], axis=1).tolist(), strict=True)
    )


def contrast(left, right, weights):
    rows = []
    for (q, x, a, _), (r, y, b, _) in zip(left, right, strict=True):
        p = (q - r) * (sum(x.values()) + sum(y.values()))
        by_piece = {k: (q + r) * (x[k] - y[k]) for k in x.keys() | y.keys()}
        whole = sum(by_piece.values())
        assert p + whole == 2 * (q * sum(x.values()) - r * sum(y.values()))
        rows.append(
            Counter(
                {
                    "observed": 1440 * (a - b),
                    "phase": p,
                    "pieces": whole,
                    "rounding": 1440 * (a - b) - p - whole,
                    **by_piece,
                }
            )
        )
    return stats({k: [r[k] / 1440 for r in rows] for k in set().union(*rows)}, weights)


def main(archive, old, measurements, legacy):
    assert __debug__
    points = (archive / "value-and-choice/points.jsonl").read_bytes()
    assert (
        sha256(points).hexdigest()
        == "05c20835003008f852ef4323d2dc689c8fb248ff86e43a3252766e77bb2c07df"
    )
    library, shift = tables(measurements, old, archive)
    zeros = [0] * len(shift)
    parse = runpy.run_path(str(legacy))["pieces"]
    arms = "cgju"
    by_key = defaultdict(dict)
    starts = {}
    for row in map(json.loads, points.splitlines()):
        key = tuple(row["key"][1:3])
        assert key[0] in range(1, 201) and key[1] in (1, 2)
        assert row["status"] == "ongoing" and row["side"] == 2 - key[1]
        t = row["time"]
        assert t in (0, 20, 40, 60) and row["arm"] in arms
        data = by_key[t, row["arm"]]
        assert key not in data
        data[key] = score(row, library, parse, shift, zeros)
        if t == 0:
            assert data[key] == starts.setdefault(key, data[key])
    keys = sorted(starts)
    assert len(keys) == 343 and len(by_key) == 16
    draws = np.random.default_rng(1).integers(0, 200, size=(20000, 200))
    freq = np.zeros((len(draws), 200), dtype=np.int16)
    np.add.at(freq, (np.arange(len(draws))[:, None], draws), 1)
    sample = freq[:, [n - 1 for n, _ in keys]]
    weights = sample / sample.sum(1, keepdims=True)
    result = {}
    for t in (0, 20, 40, 60):
        data = {}
        level = {}
        for arm in arms:
            assert sorted(by_key[t, arm]) == keys
            d = data[arm] = [by_key[t, arm][key] for key in keys]
            places = [e[0] for _, _, _, e in d if e]
            level[arm] = {
                "count": len(places),
                "first_rank": sum(y == 1 for y, _ in places),
                "fifth_or_further": sum(y >= 5 for y, _ in places),
                "promoted": sum(p for _, p in places),
                "means": stats(
                    {
                        "q": [q / 90 for q, _, _, _ in d],
                        "C-U": [a for _, _, a, _ in d],
                        "absolute": [abs(a) for _, _, a, _ in d],
                        "advanced": [int(bool(e) and e[0][0] >= 5) for _, _, _, e in d],
                    },
                    weights,
                ),
            }
        result[t] = {
            "levels": level,
            "c-g": contrast(data["c"], data["g"], weights),
            "c-u": contrast(data["c"], data["u"], weights),
        }
    print(json.dumps(result, allow_nan=False))


if __name__ == "__main__":
    main(*map(Path, sys.argv[1:]))
