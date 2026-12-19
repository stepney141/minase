"""Replay recorded SPSA updates with the 70 choices of four of eight opening pairs."""

import json
import sys
from hashlib import sha256
from itertools import combinations
from pathlib import Path

import numpy as np

RUNS = {
    "time-instability-scaling": (
        "8fcb037c1c363ad9cd110c054940ec96fcbca24862a914dcd89bd327ce9935a1",
        "d3792731e42ec02c5863026b901eb501b083f300ad2f92176cfbaab298469836",
    ),
    "nnue-gen3-search-retune": (
        "49cc672669b14f9a87f4437a7d8bc1c44e1c37eac2b2f418829c0f1f37b8ad7b",
        "d74f01c650eb53fde673f5e71c11a1b56ef5dc092e100e816ac59537bd68fa46",
    ),
}
HALVES = np.array(list(combinations(range(8), 4)))


def read(folder):
    manifest, iterations = RUNS[folder.name]
    data = (folder / "manifest.json").read_bytes()
    if sha256(data).hexdigest() != manifest:
        raise ValueError(folder)
    settings = json.loads(data)["settings"]
    rows = {}
    digest = sha256()
    for k in range(1, settings["iterations"] + 1):
        raw = (folder / "iterations" / f"{k:020}.json").read_bytes()
        digest.update(raw)
        row = json.loads(raw)
        order = row["application"]
        if row["k"] != k or order in rows:
            raise ValueError((folder, k))
        pairs = row.pop("pairs")
        first = 8 * (k - 1) + 1
        if [p["values"]["number"] for p in pairs] != list(range(first, first + 8)):
            raise ValueError(k)
        values = [p["category"] - 2 if p["category"] is not None else 0 for p in pairs]
        if sum(values) != row["d"]:
            raise ValueError(k)
        row["scores"] = values
        row["clean"] = all(
            p["category"] is not None and not any(p["failures"].values()) for p in pairs
        )
        rows[order] = row
    if digest.hexdigest() != iterations:
        raise ValueError(folder / "iterations")
    return settings, [rows[n + 1] for n in range(len(rows))]


def directions(half):
    # Lexicographic order pairs each subset with its complement in reverse order.
    other = half[:, ::-1]
    products = (half * other)[:, :35]
    same = int(np.sum(products > 0))
    opposite = int(np.sum(products < 0))
    # One half picks a winner. Each point of D in the other half adds 1/16.
    return {
        "iterations": len(half),
        "same": same,
        "opposite": opposite,
        "tied": products.size - same - opposite,
        "both_tied": int(np.sum((half == 0) & (other == 0))) // 2,
        "agreement": same / (same + opposite),
        "other_score": 0.5 + (np.sign(half) * other).mean() / 16,
    }


def rounded(x):
    return np.copysign(np.floor(np.abs(x) + 0.5), x).astype(int)


def replay(settings, rows, half):
    params = settings["parameters"]

    def column(key):
        return np.array([p[key] for p in params])

    start, low, high = column("start"), column("min"), column("max")
    n, offset = settings["iterations"], settings["a"]
    gamma, alpha = settings["gamma"], settings["alpha"]
    c_end, r_end = column("c_end"), column("r_end")
    theta = np.tile(start, (len(HALVES) + 1, 1))
    for i, row in enumerate(rows):
        k = row["k"]
        c = c_end * n**gamma / k**gamma
        a = r_end * c_end**2 * (offset + n) ** alpha / (offset + k) ** alpha
        delta = np.append(half[i] * 2, row["d"])
        theta += (a / c) * delta[:, None] * row["flip"]
        np.clip(theta, low, high, out=theta)
        if not np.allclose(theta[-1], row["theta"], rtol=0, atol=1e-10):
            raise ValueError((k, row["application"]))
    change = rounded(theta) - rounded(start)
    signs = np.sign(change[:-1]) * np.sign(change[-1])
    result = {}
    for i, p in enumerate(params):
        result[p["name"]] = {
            "change": int(change[-1, i]),
            "same": int(np.sum(signs[:, i] > 0)),
            "opposite": int(np.sum(signs[:, i] < 0)),
            "stationary": int(np.sum(change[:-1, i] == 0)),
        }
    groups = {}
    for name, subset in [
        ("search", slice(0, 85)),
        ("time", slice(85, None)),
        ("all", slice(None)),
    ]:
        concordance = signs[:, subset][:, change[-1, subset] != 0]
        total = concordance.shape[1]
        counts = np.sum(concordance > 0, axis=1)
        groups[name] = {
            "changed": total,
            "same": int(np.sum(concordance > 0)),
            "opposite": int(np.sum(concordance < 0)),
            "stationary": int(np.sum(concordance == 0)),
            "unanimous": int(np.sum(np.all(concordance > 0, axis=0))),
            "min_same": int(counts.min()),
            "max_same": int(counts.max()),
        }
    return {"groups": groups, "parameters": result}


def analyze(folder):
    settings, rows = read(folder)
    half = np.array([r["scores"] for r in rows])[:, HALVES].sum(axis=2)
    clean = np.array([r["clean"] for r in rows])
    return {
        "all": directions(half),
        "clean": directions(half[clean]),
        "replay": replay(settings, rows, half),
    }


if __name__ == "__main__":
    (root,) = sys.argv[1:]
    print(json.dumps({k: analyze(Path(root) / k) for k in RUNS}, indent=2))
