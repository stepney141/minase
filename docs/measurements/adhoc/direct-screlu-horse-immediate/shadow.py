"""Replay the first missed win, retaining the other games and their order."""

import json
import math
import runpy
import sys
from collections import Counter
from itertools import pairwise
from pathlib import Path


def trial(audit, path, name, n):
    root = Path("data/matches", name)
    manifest = json.loads((root / "manifest.json").read_bytes())
    assert manifest["max_ply"] == 4096 and manifest["rules_source"] == "lishogi"
    assert len(list((root / "pairs").glob("*.json"))) >= n >= 1
    verified = json.loads((path / "verified.json").read_bytes())
    assert sum(verified["turns"].values()) > 0
    results, affected, reasons = Counter(), [], Counter()
    roles = ("observed", "candidate", "baseline", "both")
    bins = {k: [0] * 5 for k in roles}
    crossed = dict.fromkeys(roles)
    with (path / (name + ".jsonl")).open() as source:
        for i in range(1, n + 1):
            item = json.loads((root / "pairs" / f"{i:020}.json").read_bytes())
            assert item["pair_number"] == i and len(item["games"]) == 2
            pair = {key: [] for key in roles}
            for j, game in enumerate(item["games"], 1):
                row = json.loads(next(source))
                assert (row["run"], row["number"], row["game"]) == (name, i, j)
                turns = game["turns"]
                assert row["turns"] == len(turns)
                assert row["plies"] == len(turns) + len(item["opening"]["moves"])
                assert row["candidate"] == game["candidate_color"]
                assert row["outcome"] == game["termination"]
                actual = audit["points"](game)
                events = [r for r in row["incidents"] if r["win"]]
                assert all(a["ply"] < b["ply"] for a, b in pairwise(events))
                reasons.update(e["win"][1] for e in events)
                results["turns"] += len(turns)
                results["elapsed_ns"] += sum(t["think_time_ns"] for t in turns)
                results["cutoffs"] += actual is None
                if events:
                    e = events[0]
                    chosen = turns[e["hand"] - 1]
                    assert e["move"] == chosen["response"]["usi"] and e["side"] == chosen["side"]
                    winner = 2 * int(e["side"] == row["candidate"])
                    who = "candidate" if winner else "baseline"
                    results["games"] += 1
                    results["delayed"] += row["plies"] - e["ply"]
                    results["after_ns"] += sum(t["think_time_ns"] for t in turns[e["hand"] :])
                    if actual != winner:
                        affected.append(
                            dict(
                                pair=i,
                                game=j,
                                role=who,
                                original=actual,
                                length=row["plies"],
                                missed=len(events),
                                ply=e["ply"],
                                move=e["move"],
                                win=e["win"],
                                last=events[-1]["ply"],
                            )
                        )
                for key in roles:
                    first = next(
                        (
                            r
                            for r in events
                            if key == "both"
                            or (key == "candidate" and row["candidate"] == r["side"])
                            or (key == "baseline" and row["candidate"] != r["side"])
                        ),
                        None,
                    )
                    pair[key].append(
                        actual if first is None else 2 * int(row["candidate"] == first["side"])
                    )
            for key, scores in pair.items():
                cell = None if None in scores else sum(scores)
                if key == "observed":
                    assert cell == item["category"]
                if cell is None:
                    continue
                bins[key][cell] += 1
                if crossed[key] is None:
                    value = audit["likelihood"](bins[key])
                    if abs(value) >= math.log(19):
                        crossed[key] = [i, "H1" if value > 0 else "H0"]
        assert not source.read()
    assert sum(reasons.values()) == sum(
        v for k, v in verified["turns"].items() if k.startswith("win-")
    )
    cases = {}
    for key, cells in bins.items():
        valid = sum(cells)
        cases[key] = dict(
            bins=cells,
            valid=valid,
            llr=audit["likelihood"](cells),
            first=crossed[key],
            rate=sum(i * v for i, v in enumerate(cells)) / (4 * valid),
        )
    return dict(n=n, totals=results, reasons=reasons, changed=affected, scores=cases)


if __name__ == "__main__":
    assert __debug__
    _, module, work, run, count = sys.argv
    print(json.dumps(trial(runpy.run_path(module), Path(work), run, int(count)), allow_nan=False))
