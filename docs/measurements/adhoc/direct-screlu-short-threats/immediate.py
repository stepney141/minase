"""Classify immediate winning opportunities by turn and by game."""

import json
import sys
from collections import Counter
from pathlib import Path

ROLES = ("candidate", "baseline")


def gather(d, folder):
    names = json.loads((d / "study.json").read_bytes())["runs"]
    all_runs = {}
    groups = {}
    unusual = []
    delayed = []
    for label in ["main", "excluded"]:
        totals = {role: Counter() for role in ROLES}
        suffix = ".jsonl" if label == "main" else "-excluded.jsonl"
        for run in names:
            stats = {k: Counter() for k in ROLES}
            path = folder / (run + suffix)
            with path.open() as f:
                rows = [json.loads(line) for line in f]
            ref = [json.loads(line) for line in (d / (run + ".jsonl")).read_bytes().splitlines()]
            known = {(r["pair"], r["game"]) for r in ref}
            target = (
                known
                if label == "main"
                else {(n, g) for n in range(1, 201) for g in (1, 2)} - known
            )
            assert len(target) == len(rows) and target == {(r["pair"], r["game"]) for r in rows}
            probe = {}
            if label == "main":
                with (d / "broad" / (run + ".jsonl")).open() as f:
                    for line in f:
                        r = json.loads(line)
                        probe[(r["pair"], r["game"])] = {t["ply"] for t in r["events"]}
            for r in rows:
                gamekey = r["pair"], r["game"]
                end = r["result"]
                winner = end["winner"] if end["kind"] == "adjudicated_win" else None
                assert sum(r["attempts"]) >= r["turns"]
                for k, role in enumerate(ROLES):
                    c = stats[role]
                    offers = r["offers"][k]
                    played = r["played"][k]
                    events = [t for t in r["events"] if t["role"] == k]
                    assert played in (0, 1) and offers == played + len(events)
                    c.update(
                        games=1,
                        candidates=r["attempts"][k],
                        offers=offers,
                        played=played,
                        missed=len(events),
                        games_with_misses=bool(events),
                    )
                    for reason, num in r["reasons"][k].items():
                        c["available:" + reason] += num
                    if not events:
                        continue
                    actor = events[0]["actor"]
                    assert (actor == r["candidate"]) == (not k)
                    c["winning_misses"] += int(winner == actor)
                    record = dict(
                        run=run,
                        pair=r["pair"],
                        game=r["game"],
                        role=role,
                        actor=actor,
                        missed=len(events),
                        first=events[0]["ply"],
                        delay=events[0]["left"],
                        result=end,
                    )
                    delayed.append(record)
                    for t in events:
                        assert actor == t["actor"] and t["choices"]
                        for reason in t["choices"]:
                            c["missed:" + reason] += 1
                        if label == "main" and t["ply"] - 1 in probe[gamekey]:
                            c["previous_check_only"] += 1
                    if winner != actor:
                        unusual.append({**record, "events": events})
                    if run.endswith("vs-v351-ltc") and gamekey == (123, 1) and k == 1:
                        for ply, mv in [(1184, "10i11k"), (1570, "9j11k"), (1674, "9j11k")]:
                            (case,) = [q for q in events if q["ply"] == ply]
                            assert mv in case["choices"]["BareKing"]
            for role, items in stats.items():
                totals[role].update(items)
            all_runs[run + suffix] = stats
        groups[label] = totals
    delayed.sort(key=lambda r: -r["delay"])
    return dict(
        all=groups["main"],
        excluded=groups["excluded"],
        runs=all_runs,
        delayed=delayed,
        unusual=unusual,
    )


if __name__ == "__main__":
    print(json.dumps(gather(*map(Path, sys.argv[1:]))))
