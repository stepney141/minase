"""Compare fixed checkpoint predictions with the teacher's search and its recorded game results."""

import hashlib
import json
import math
import statistics
import struct
import sys
from pathlib import Path

import numpy as np


def labels(raw, rows):
    """Recover outcome from the side to move and check the saved ply and signed teacher value."""
    assert raw[:8] == b"MNSD\x03\0\0\0"
    budget, _, games, entries = struct.unpack_from("<4Q", raw, 120)
    assert budget == 20000 and len(raw) == 152 + 161 * games + 7 * entries
    offset = 152
    headers = []
    for _ in range(games):
        game, origin, winner, end, pad, _, length = struct.unpack_from(
            "<IBBBBHI", raw, offset
        )
        side = raw[offset + 158]
        assert origin == pad == 0 and side in (0, 1) and length > 0
        assert end in range(1, 14) and (winner == 2 if 8 <= end <= 11 else winner < 2)
        headers.append((game, winner, end, side, length, offset + 161))
        offset += 161 + length * 7
    assert offset == len(raw)
    data = np.array(headers)
    assert np.all(np.diff(data[:, 0]) > 0)
    selected = np.searchsorted(data[:, 0], rows[:, 2])
    game, winner, end, side, length, first = data[selected].T
    np.testing.assert_array_equal(game, rows[:, 2])
    ply = rows[:, 3]
    assert np.all((ply >= 0) & (ply + 1 < length))
    addr = first + ply * 7
    content = np.frombuffer(raw, dtype="u1")
    assert np.all((content[addr + 4] & 15) == 0)
    np.testing.assert_array_equal(
        content[addr + 2] + 256 * content[addr + 3].astype(int), rows[:, 4] % 65536
    )
    value = np.where(winner == 2, 0.5, winner == (side ^ (ply % 2)))
    return np.column_stack((value, end))


def summary(delta, starts, critical):
    """Position-weighted mean with a game-clustered interval."""
    n, m = len(delta), len(starts)
    assert n >= m > 1
    mean = float(delta.mean())
    centered = np.add.reduceat(delta - mean, starts)
    radius = critical * math.sqrt(m / (m - 1) * (centered @ centered)) / n
    return [mean, mean - radius, mean + radius]


def compare(rows, outcomes, names, plan, reference):
    splits = np.flatnonzero(np.any(np.diff(rows[:, 1:3], axis=0), axis=1)) + 1
    starts = np.r_[0, splits]
    sizes = np.diff(np.r_[starts, len(rows)])
    assert len(starts) == len(np.unique(rows[:, 1:3], axis=0))
    assert np.array_equal(np.repeat(outcomes[starts, 1], sizes), outcomes[:, 1])
    adjudicated = outcomes[:, 1] == 13
    assert 0 < adjudicated.sum() < len(rows)
    masks = {"adjudicated": adjudicated, "other": ~adjudicated}
    counts = {
        key: [int(mask.sum()), int(mask[starts].sum())] for key, mask in masks.items()
    }
    scale = plan["scale"]

    def probability(cp):
        return (np.tanh(cp / (2 * scale)) + 1) / 2

    score = {name: probability(rows[:, 6 + 2 * j]) for j, name in enumerate(names)}
    targets = {"teacher": probability(rows[:, 4]), "result": outcomes[:, 0]}
    comparisons = {**plan["comparisons"], "slowearly": [["slow1-6", "slow1-3"]]}
    assert len(comparisons) == 6
    critical = statistics.NormalDist().inv_cdf(1 - 0.05 / (2 * 5 * len(comparisons)))

    def losses(group):
        return {key: ((group - t) ** 2).mean(axis=0) for key, t in targets.items()}

    def breakdown(group):
        spread = ((group[0] - group[1]) / 2) ** 2
        saved = {"spread": float(spread.mean())}
        for key, actual in losses(group).items():
            pooled = (group.mean(axis=0) - targets[key]) ** 2
            np.testing.assert_allclose(pooled + spread, actual, atol=1e-14, rtol=0)
            saved[key] = [float(actual.mean()), float(pooled.mean())]
        return saved

    contrasts = {}
    for key, pairs in comparisons.items():
        a, b = [np.array([score[x] for x in side]) for side in zip(*pairs, strict=True)]
        first, second = losses(a), losses(b)
        change = {t: first[t] - second[t] for t in targets}
        report = {t: summary(d, starts, critical) for t, d in change.items()}
        if key != "slowearly":
            np.testing.assert_allclose(
                report["teacher"][0], reference[key]["integer"][0], atol=1e-14, rtol=0
            )
        delta = change["result"]
        for label, mask in masks.items():
            subset = np.cumsum(np.r_[0, sizes[mask[starts]][:-1]])
            report[label] = summary(delta[mask], subset, critical)
        games = np.add.reduceat(delta, starts) / sizes
        report["by_game"] = summary(games, np.arange(len(games)), critical)
        if key == "last":

            def direction(d):
                return np.where(np.abs(d) <= 1e-14, 1, np.where(d < 0, 0, 2))

            bins = 3 * direction(change["teacher"]) + direction(delta)
            report["directions"] = np.bincount(bins, minlength=9).reshape(3, 3).tolist()
            report["first"], report["second"] = breakdown(a), breakdown(b)
        contrasts[key] = report
    reasons, freq = np.unique(outcomes[starts, 1], return_counts=True)
    return {
        "counts": counts,
        "reasons": dict(
            zip(map(str, reasons.astype(int)), map(int, freq), strict=True)
        ),
        "critical": critical,
        "contrasts": contrasts,
    }


def run(root):
    folder = Path(__file__).parent
    design = json.loads((folder / "design.json").read_bytes())
    base = folder.parent / "direct-screlu-gen3-validation"
    inputs = {}
    for key, digest in design["hashes"].items():
        raw = (base / key).read_bytes()
        assert hashlib.sha256(raw).hexdigest() == digest
        inputs[key] = json.loads(raw)
    report = inputs["loss.json"]
    cfg = json.loads((root / "fast1/config.json").read_bytes())
    files = cfg["inputs"]["files"]
    order = "".join(item["sha256"] + "\n" for item in files)
    assert hashlib.sha256(order.encode()).hexdigest() == design["input_order_sha256"]
    assert len(files) == report["counts"]["books"]
    with (root / "held-out/raw/scores.tsv").open("rb") as f:
        assert hashlib.file_digest(f, "sha256").hexdigest() == report["sha256"][1]
        f.seek(0)
        rows = np.loadtxt(f)
    names = list(report["networks"])
    assert rows.shape == (report["counts"]["sample"], 5 + 2 * len(names))
    assert np.isfinite(rows).all() and np.all(np.diff(rows[:, 0]) > 0)
    meta = rows[:, :5].astype(int)
    np.testing.assert_array_equal(meta, rows[:, :5])
    assert np.array_equal(np.unique(meta[:, 1]), np.arange(len(files)))
    assert (np.diff(meta[:, 1]) >= 0).all()
    endings = []
    for i, item in enumerate(files):
        raw = Path(item["path"]).read_bytes()
        assert hashlib.sha256(raw).hexdigest() == item["sha256"]
        endings.append(labels(raw, meta[meta[:, 1] == i]))
        del raw
    results = compare(
        rows,
        np.concatenate(endings),
        names,
        inputs["paired-policy.json"],
        inputs["paired.json"]["contrasts"],
    )
    assert sum(results["reasons"].values()) == report["sample_games"]
    return results


if __name__ == "__main__":
    assert __debug__ and len(sys.argv) == 2
    print(json.dumps(run(Path(sys.argv[1])), allow_nan=False, indent=2))
