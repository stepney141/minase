"""Check both wins and clock overruns in the interrupted coefficient comparison."""

import json
import subprocess
import sys
from pathlib import Path


def read(path):
    return json.loads(path.read_bytes())


def points(g):
    t = g["termination"]
    if t["kind"] == "adjudicated_draw":
        return 1
    if t["kind"] == "adjudicated_win":
        return int(t["winner"] == g["candidate_color"]) * 2
    assert t["kind"] == "forfeit" and t["reason"] == "time_forfeit"
    return int(t["loser"] != g["candidate_color"]) * 2


def audit(old, llr, new=None):
    first = old.name.endswith("-time-stop")
    assert first or old.name.endswith("-second-stop")
    pairs, tasks, cores = (49, 10, 17) if first else (22, 7, 11)
    if new is not None:
        a, b = [read(d / "manifest.json") for d in (old, new)]
        assert a.pop("concurrency") == tasks and b.pop("concurrency") == 7 and a == b
        x, y = [read(d / "invocations.json") for d in (old, new)]
        assert (
            x[0]["cpu"].pop("logical_cores") == cores
            and y[0]["cpu"].pop("logical_cores") == 11
            and x == y
        )
    counts = [0] * 5
    clean = [0] * 5
    missing = [0, 0]
    measured = [0, 0]
    maximum = [0.0, 0.0]
    skipped = []
    failed = []
    files = sorted((old / "pairs").glob("*.json"))
    assert len(files) == pairs
    for i, path in enumerate(files, 1):
        row = read(path)
        assert row["pair_number"] == i and path.name == f"{i:020}.json" and len(row["games"]) == 2
        if new is not None:
            other = read(new / "pairs" / path.name)
            for k in ("pair_number", "pair_seed", "opening"):
                assert row[k] == other[k]
            for g, h in zip(row["games"], other["games"], strict=True):
                for k in ("candidate_seed", "baseline_seed", "candidate_color"):
                    assert g[k] == h[k]
        affected = False
        for j, g in enumerate(row["games"], 1):
            assert g["candidate_color"] == ("black" if j == 1 else "white")
            t = g["termination"]
            for turn in g["turns"]:
                which = int(turn["side"] != g["candidate_color"])
                elapsed = turn["think_time_ns"] / 1e6
                complete = turn["completed_time_ms"]
                if complete is None:
                    missing[which] += 1
                    gap = None
                else:
                    measured[which] += 1
                    gap = elapsed - complete
                    maximum[which] = max(maximum[which], gap)
            if t["kind"] == "forfeit":
                assert t["reason"] == "time_forfeit" and t["loser"] == turn["side"]
                assert turn["response"] == {"kind": "failure", "reason": "time_forfeit"}
                failed.append(
                    [
                        i,
                        j,
                        which,
                        len(row["opening"]["moves"]) + len(g["turns"]),
                        elapsed,
                        complete,
                        gap,
                    ]
                )
                affected = True
        if any(g["termination"]["kind"] == "cutoff" for g in row["games"]):
            assert row["category"] is None and not affected
            skipped.append(i)
        else:
            total = sum(points(g) for g in row["games"])
            assert total == row["category"]
            counts[total] += 1
            if not affected:
                clean[total] += 1
    if first:
        assert skipped == [7] and len(failed) == 7 and sum(clean) == 43
    else:
        assert (
            not skipped
            and len(failed) == 1
            and failed[0][:4] == [15, 2, 1, 1877]
            and sum(clean) == 21
        )
    out = dict(
        cutoff=skipped, failures=failed, completed=measured, missing=missing, max_gap=maximum
    )
    for name, bins in [("all", counts), ("no_forfeit", clean)]:
        value = subprocess.check_output([llr, *map(str, bins)], text=True)
        out[name] = dict(bins=bins, llr=float(value))
    print(json.dumps(out, allow_nan=False))


if __name__ == "__main__":
    old, llr, *new = map(Path, sys.argv[1:])
    assert len(new) <= 1
    audit(old, llr, *new)
