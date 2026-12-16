"""Bound the number of distinct lost games with a forced checking win."""

import json
import runpy
import sys
from collections import Counter
from pathlib import Path
from statistics import median


def lines(path):
    with path.open() as f:
        for line in f:
            yield json.loads(line)


def collect(load, folder):
    rows = load(folder / "checking.jsonl")
    pending = []
    for label in ("deep", "round-8388608", "round-33554432", "round-134217728"):
        unresolved = {k[:2] for k, r in rows.items() if r["unknown"]}
        more = load(folder / (label + ".jsonl"))
        assert set(more) == {k for k in rows if k[:2] in unresolved}
        pending.append(sum(sum(r["unknown"].values()) for r in rows.values()))
        for k, r in more.items():
            old = rows[k]
            assert all(r[u] == old[u] for u in ("tested", "turns", "result", "candidate"))
            assert {v["hand"] for v in old["found"]} <= {v["hand"] for v in r["found"]}
            rows[k] = r
    pending.append(sum(sum(r["unknown"].values()) for r in rows.values()))
    confirmed = {
        (r["run"], r["pair"], r["game"], x["hand"]) for r in rows.values() for x in r["found"]
    }
    cases = json.loads((folder / "summary.json").read_bytes())["cases"]
    assert confirmed == {tuple(c["key"]) for c in cases}
    stats = {}
    for k, side in (("candidate", True), ("baseline", False)):
        losses = {
            g
            for g, x in rows.items()
            if x["result"]["kind"] == "adjudicated_win"
            and (x["result"]["winner"] != x["candidate"]) == side
        }
        mates = {tuple(c["key"][:3]) for c in cases if c["role"] == k}
        assert mates <= losses
        unresolved = {g for g in losses if rows[g]["unknown"]}
        stats[k] = dict(
            losses=len(losses),
            mates=len(mates),
            possible=len(mates | unresolved),
            unresolved=len(unresolved),
            turns=sum(sum(rows[g]["unknown"].values()) for g in losses),
        )
    assert sum(v["turns"] for v in stats.values()) == pending[-1]
    short = Counter()
    for row in lines(folder / "other.jsonl"):
        for turn in row["examined"]:
            short.update(
                positions=1,
                immediate=int(turn["win"] is not None),
                three=int(turn["three"] is not None),
            )
    assert short["positions"] == sum(r["tested"] for r in rows.values())
    return dict(roles=stats, short=short, pending=pending)


def defense(folder):
    cases = {}
    for r in lines(folder / "defense.jsonl"):
        for m in r["avoid_six"]:
            key = r["pair"], r["game"], r["hand"], m
            assert key not in cases
            cases[key] = set()
    status = Counter()
    for r in lines(folder / "last.jsonl"):
        key = r["pair"], r["game"], r["hand"], r["move"]
        assert not cases[key]
        cases[key].add(r["status"])
        status[r["status"]] += 1
    assert all(len(s) == 1 for s in cases.values())
    n = Counter()
    length = []
    for r in lines(folder / "continuations.jsonl"):
        if "role" in r:
            continue
        key = r["pair"], r["game"], r["hand"], r["move"]
        assert r["limit"] in (20000, 80000) and r["limit"] not in cases[key]
        cases[key].add(r["limit"])
        assert r["status"] in ("win black mate", "win white mate")
        outcome = "won" if r["status"].split()[1] == r["side"] else "lost"
        n[outcome] += 1
        length.append(len(r["trace"]))
    assert all(len(s) == 3 for s in cases.values())
    return dict(next_mate=status, results=n, continued=length)


if __name__ == "__main__":
    src, folder = map(Path, sys.argv[1:])
    load = runpy.run_path(str(src / "direct-screlu-move-limit/compare.py"))["load"]
    report = dict(**collect(load, folder), **defense(folder))
    if report["continued"]:
        report["median"] = median(report["continued"])
        report["longest"] = max(report["continued"])
    del report["continued"]
    print(json.dumps(report, allow_nan=False))
