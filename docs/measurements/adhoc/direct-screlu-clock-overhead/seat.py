"""Score the integrated engine by launch slot and first move after the opening."""

import json
import runpy
import sys
from pathlib import Path

import numpy as np


def read(directory, reverse):
    score = {}
    openings = {}
    excluded = []
    record = [0, 0, 0]
    base = Path("data/matches", directory)
    m = json.loads((base / "manifest.json").read_bytes())
    assert m["mode"] == {"kind": "elo"} and not m["ponder"] and m["max_ply"] == 4096
    role = "baseline" if reverse else "candidate"
    for i in range(1, 201):
        r = json.loads((base / "pairs" / f"{i:020}.json").read_bytes())
        assert i == r["pair_number"]
        openings[i] = r["opening"]
        first = ("black", "white")[len(r["opening"]["moves"]) % 2]
        games = r["games"]
        assert [g["candidate_color"] for g in games] == ["black", "white"]
        points = []
        by_order = {}
        for game in games:
            q = point(game)
            points.append(q)
            assert game["turns"][0]["side"] == first
            moves_first = (game["candidate_color"] == first) != reverse
            if q is not None:
                s = 2 - q if reverse else q
                record[s] += 1
                by_order[moves_first] = s / 2
        if None in points:
            assert r["category"] is None
            excluded.append(i)
            continue
        assert sum(points) == r["category"]
        score[i] = [by_order[True], by_order[False]]
    n = sum(record)
    points = record[2] + record[1] / 2
    a = np.asarray(list(score.values()))
    valid = dict(
        wins=(a == 1).sum(axis=0).tolist(),
        draws=(a == 0.5).sum(axis=0).tolist(),
        rates=a.mean(axis=0).tolist(),
        score=float(a.mean()),
    )
    return (
        dict(
            name=directory,
            slot=role,
            excluded=excluded,
            valid=valid,
            bounds=[points / 400, (points + 400 - n) / 400],
        ),
        score,
        openings,
        m,
    )


def compare(a, b):
    common = sorted(a.keys() & b.keys())
    changes = np.asarray([np.subtract(b[i], a[i]) for i in common])
    x = np.column_stack((changes, changes.mean(axis=1)))
    ids = np.random.default_rng(1).integers(0, len(x), size=(10000, len(x)))
    low, high = np.percentile(x[ids].mean(axis=1), [2.5, 97.5], axis=0)
    return dict(n=len(x), diff=x.mean(axis=0).tolist(), lower=low.tolist(), upper=high.tolist())


if __name__ == "__main__":
    assert __debug__
    point = runpy.run_path(sys.argv[1])["point"]
    spec = json.loads(Path(sys.argv[2]).read_bytes())
    x, a, left, m = read(spec["matches"][0], False)
    y, _, _, _ = read(spec["matches"][1], False)
    result = dict(runs=[x, y])
    if len(sys.argv) > 3:
        assert sys.argv[3] == "reverse" and len(sys.argv) == 4
        directory = spec["new_match"].split("--run-dir data/matches/")[1].split()[0]
        z, b, right, r = read(directory, True)
        for key in (
            "engine_threads",
            "hash_mb",
            "seed",
            "canonical_rules",
            "concurrency",
            "mode",
            "ponder",
        ):
            assert m[key] == r[key]
        for i, j in (("candidate", "baseline"), ("baseline", "candidate")):
            for key in ("identity", "network_sha256", "limit"):
                assert m[i][key] == r[j][key]
            assert m[i]["options"][0][0] == r[j]["options"][0][0] == "EvalFile"
            assert len(m[i]["options"]) == len(r[j]["options"]) == 1
        assert left == right
        result["runs"].append(z)
        result["paired"] = compare(a, b)
    print(json.dumps(result, allow_nan=False))
