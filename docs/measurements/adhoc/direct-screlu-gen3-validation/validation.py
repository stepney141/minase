"""Audit one fixed subsample of generation-three validation positions."""

import hashlib
import json
import math
import subprocess
import sys
from pathlib import Path

import numpy as np


def read(path):
    return json.loads(path.read_bytes())


def sha(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def hash64(seed, values):
    x = np.uint64(seed) ^ (values * np.uint64(0x9E3779B97F4A7C15))
    x = (x ^ (x >> 30)) * np.uint64(0xBF58476D1CE4E5B9)
    x = (x ^ (x >> 27)) * np.uint64(0x94D049BB133111EB)
    return x ^ (x >> 31)


def sample(n):
    chosen = []
    for a in range(0, n, 1 << 18):
        i = np.arange(a, min(a + (1 << 18), n), dtype=np.uint64)
        chosen.append(i[hash64(0x7331159421542734, i) % 128 == 0])
    return np.concatenate(chosen)


def verify(counts, positions):
    # Recover the full validation split from contiguous indices within each game.
    valid = hashlib.sha256()
    total = offset = books = games = 0
    seen = set()
    sizes = []
    game_rows = []
    keys = []
    for line in counts.read_text().splitlines():
        kind, *ints = line.split("\t")
        b, *fields = map(int, ints)
        assert b == books
        if kind == "game":
            game, start, length = fields
            assert length >= 0
            game_rows.append((game, start, length))
            continue
        assert kind == "book"
        seed, heldout, entries, chosen, end, count = fields
        assert seed not in seen and end > total and count >= heldout == len(game_rows)
        seen.add(seed)
        ids, starts, lengths = np.array(game_rows, dtype=np.int64).T
        assert (np.diff(ids) > 0).all()
        assert (hash64(seed, ids.astype(np.uint64)) % 20 == 0).all()
        assert (starts >= total).all() and (starts + lengths <= end).all()
        assert (np.diff(starts) >= lengths[:-1]).all()
        assert lengths.sum() == entries
        base = np.cumsum(lengths) - lengths
        indexes = np.repeat(starts - base, lengths) + np.arange(entries)
        valid.update(indexes.astype("<u8").tobytes())
        rows = positions[offset : offset + chosen]
        assert len(rows) == chosen and (rows[:, 1] == b).all()
        within = rows[:, 0] - sum(sizes)
        assert (within >= 0).all() and (within < entries).all()
        at = np.searchsorted(np.cumsum(lengths), within, side="right")
        assert np.array_equal(rows[:, 2], ids[at])
        assert np.all(rows[:, 3] >= within - base[at])
        keys.extend((b, g) for g in ids)
        sizes.append(entries)
        offset += chosen
        books += 1
        games += count
        total = end
        game_rows.clear()
    assert not game_rows and offset == len(positions)
    assert len(np.unique(positions[:, 1:4], axis=0)) == offset
    assert np.array_equal(positions[:, 0], sample(sum(sizes)))
    return {
        "validation_hash": valid.hexdigest(),
        "validation_games": len(keys),
        "validation_positions": sum(sizes),
        "positions": total,
        "games": games,
        "sample": offset,
        "books": books,
    }


def inputs(folder):
    policy = read(folder / "policy.json")
    cfg = read(folder / "fast1/config.json")
    files = cfg["inputs"]["files"]
    assert (
        policy["k_t"] == 733.1159421542734
        and cfg["architecture"]["K_t"] == policy["k_t"]
    )
    assert len(files) == 129
    paths = [Path(r["path"]) for r in files]
    digests = "".join(f"{r['sha256']}\n" for r in files)
    assert hashlib.sha256(digests.encode()).hexdigest() == policy["inputs"]
    weights = {"G": (folder / "positions/reference.npz", folder / "g-b.bin")}
    cuts = {}
    for arm in policy["runs"]:
        raw = folder / "verified" / arm
        verified = read(raw / "report.json")
        test = read(folder / "diagnostics" / arm / "checks.json")
        chosen = verified["selection"]
        assert chosen["last"] == 8
        for n in sorted(map(int, test)):
            detail = test[str(n)]
            if not detail["eligible"]:
                continue
            net = raw / f"{n}.bin"
            assert sha(net) == detail["sha"] == verified["networks"][str(n)]
            weights[f"{arm}-{n}"] = (folder / f"{arm}-checkpoints/{n}.npz", net)
        cuts[arm] = {k: f"{arm}-{chosen[k]}" for k in ["last", "best", "patience"]}
    assert sha(weights["G"][1]) == read(folder / "contrasts.json")["fixed"]["g"]
    return paths, weights, cuts, policy, cfg


def score(folder, raw, program):
    paths, weights, _, _, cfg = inputs(folder)
    for path, r in zip(paths, cfg["inputs"]["files"], strict=True):
        assert sha(path) == r["sha256"]
    args = [program, *(path for pair in weights.values() for path in pair)]
    raw.mkdir()
    with (raw / "scores.tsv").open("x") as out, (raw / "index.tsv").open("x") as index:
        subprocess.run(
            args,
            input="".join(str(path) + "\n" for path in paths),
            stdout=out,
            stderr=index,
            text=True,
            check=True,
        )
    print(json.dumps(list(weights)))


def evaluate(matrix, labels, cuts, scale):
    # For each held-out game, keep all of its sampled positions together.
    games, inverse = np.unique(matrix[:, 1:3], axis=0, return_inverse=True)
    n, m = len(matrix), len(games)
    assert n >= m >= 2 and np.isfinite(matrix).all()
    assert matrix.shape == (n, 5 + 2 * len(labels))
    assert np.array_equal(matrix[:, :5], matrix[:, :5].astype(np.int64))
    assert np.array_equal(matrix[:, 6::2], matrix[:, 6::2].astype(np.int64))
    assert np.max(np.abs(matrix[:, 6::2])) <= 28999
    target = matrix[:, 4]

    def sigmoid(scores):
        return 1 / (1 + np.exp(-scores / scale))

    def interval(xs):
        mean = float(xs.mean())
        residuals = np.bincount(inverse, xs - mean)
        se = math.sqrt(np.sum(residuals**2) * m / (m - 1)) / n
        return [mean, mean - 1.96 * se, mean + 1.96 * se]

    p = sigmoid(target)
    magnitude = np.abs(target) / scale
    bands = [magnitude < 1, (magnitude >= 1) & (magnitude < 3), magnitude >= 3]
    assert sum(int(mask.sum()) for mask in bands) == n
    results = {}
    vectors = {}
    for j, name in enumerate(labels):
        both = matrix[:, 5 + 2 * j : 7 + 2 * j]
        diff = (sigmoid(both) - p[:, None]) ** 2
        vectors[name] = diff
        shift = both[:, 1] - both[:, 0]
        results[name] = {
            "loss": diff.mean(axis=0).tolist(),
            "change": interval(diff[:, 1] - diff[:, 0]),
            "bias": float(shift.mean()),
            "mae": float(abs(shift).mean()),
            "bands": [
                {
                    "loss": diff[mask].mean(axis=0).tolist(),
                    "mae": abs(both[mask] - target[mask, None]).mean(axis=0).tolist(),
                }
                for mask in bands
            ],
        }
    runs = {}
    for arm, chosen in cuts.items():
        saved = [k for k in labels if k.startswith(arm + "-")]
        best = chosen["best"]
        assert best in saved
        minima = [
            [
                k
                for k in saved
                if results[k]["loss"][i] == min(results[t]["loss"][i] for t in saved)
            ]
            for i in range(2)
        ]
        vs_best = {}
        for name in saved:
            d = vectors[name] - vectors[best]
            vs_best[name] = {
                "float": interval(d[:, 0]),
                "integer": interval(d[:, 1]),
                "change": interval(d[:, 1] - d[:, 0]),
            }
        runs[arm] = {"choices": chosen, "minima": minima, "vs_best": vs_best}
    return {
        "sample_games": m,
        "band_sizes": [int(mask.sum()) for mask in bands],
        "networks": results,
        "runs": runs,
    }


def report(folder, raw):
    paths, weights, cuts, policy, cfg = inputs(folder)
    values = np.loadtxt(raw / "scores.tsv")
    totals = verify(raw / "index.tsv", values[:, :5].astype(np.int64))
    assert totals["books"] == len(paths) and totals["games"] == 961860
    assert totals["validation_positions"] == policy["validation"]
    assert totals["positions"] == policy["training"] + policy["validation"]
    assert (
        totals["validation_hash"] == cfg["preprocessing"]["validation_indices_sha256"]
    )
    return {
        "sha256": [sha(raw / k) for k in ("index.tsv", "scores.tsv")],
        "weights": {label: sha(file) for label, (_, file) in weights.items()},
        "counts": totals,
        **evaluate(values, list(weights), cuts, policy["k_t"]),
    }


if __name__ == "__main__":
    assert __debug__ and len(sys.argv) in {3, 4}
    data, out = map(Path, sys.argv[1:3])
    if len(sys.argv) == 4:
        score(data, out, Path(sys.argv[3]))
    else:
        print(json.dumps(report(data, out), allow_nan=False, indent=2))
