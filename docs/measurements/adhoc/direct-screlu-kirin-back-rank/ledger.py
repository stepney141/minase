"""Check the material involved in exchanges and compare the same original games."""

import json
import runpy
import sys
from collections import Counter
from pathlib import Path

import numpy as np


def moves(entry, base, limit, branch):
    if branch == "source":
        name, pair, game = entry["key"]
        raw = json.loads(Path("data/matches", name, "pairs", f"{pair:020}.json").read_bytes())
        record = raw["games"][game - 1]
        assert entry["side"] == game - 1
        full = raw["opening"]["moves"] + [t["response"]["usi"] for t in record["turns"]]
        first = entry["moves"] + [entry["original"]]
        assert full[: len(first)] == first
        return full[:160]
    trial = json.loads((base / str(limit) / f"{entry['index']:04}-{branch}.json").read_bytes())
    assert trial["moves"][0] == entry[branch] and trial["key"] == entry["key"]
    return (entry["moves"] + trial["moves"])[:160]


def report(base, notation, legacy, credit, limit):
    api = runpy.run_path(str(notation))
    obs = runpy.run_path(str(base / "results.py"))["observations"]
    start = api["parse_board"](api["START"])
    track = runpy.run_path(str(credit))["track"]
    value = runpy.run_path(str(legacy))["value"]
    cases = [json.loads(t) for t in (base / "turns.jsonl").open()]
    facts = json.loads((base / f"facts-{limit}.json").read_bytes())
    assert len(cases) == 190
    results = {}
    per_game = []
    for j, branch in enumerate(("alternative", "original", "source")):
        targets = Counter()
        totals = Counter()
        records = []
        for i, r in enumerate(cases):
            hist = moves(r, base, limit, branch)
            stats = obs(api, r, hist)
            if j < 2:
                record = facts[i * 2 + j]
                assert record["key"] == r["key"] and record["label"] == branch
                assert all(record[k] == v for k, v in stats.items())
            totals.update(stats)
            series, _ = track(api, value, start, hist, 0)
            ledger = series["160"][r["side"]]
            targets.update({k[2:]: v for k, v in ledger["targets"].items() if k.startswith("O.")})
            get, promote, lost = ledger["ledger"]["O"]
            assert bool(ledger["counts"].get("O.took", 0)) == stats["took"]
            assert bool(ledger["counts"].get("O.lost", 0)) == stats["lost"]
            records.append([get, promote, lost])
        raw = np.asarray(records)
        assert (
            sum(n * value(t[-1], t.startswith("+")) for t, n in targets.items()) == raw[:, 0].sum()
        )
        results[branch] = dict(events=totals, targets=targets, totals=raw.sum(axis=0).tolist())
        per_game.append(raw)
    delta = per_game[0] - per_game[1]
    w = np.random.default_rng(1).multinomial(190, [1 / 190] * 190, 10000)
    results["paired"] = [
        delta.mean(axis=0).tolist(),
        *np.percentile(w @ delta / 190, [2.5, 97.5], axis=0).tolist(),
    ]
    return results


if __name__ == "__main__":
    print(json.dumps(report(*map(Path, sys.argv[1:5]), int(sys.argv[5])), allow_nan=False))
