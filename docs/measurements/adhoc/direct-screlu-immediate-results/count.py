"""Cross-check one-ply alternatives against the games, retaining both games of a pair."""

import json
import sys
from collections import Counter
from pathlib import Path


def describe(folder, name):
    root = Path("data/matches", name)
    m = json.loads((root / "manifest.json").read_bytes())
    assert m["mode"] == {"kind": "elo"} and m["max_ply"] == 4096
    cap = 4096
    runs = json.loads((root / "invocations.json").read_bytes())
    n = runs[0]["target_pairs"]
    assert all(r["target_pairs"] == n for r in runs)
    totals = Counter()
    reasons = Counter()
    results = Counter()
    rare = []
    offers = Counter()
    draw_rows = []
    with (folder / (name + ".jsonl")).open() as src:
        for i in range(1, n + 1):
            pair = json.loads((root / "pairs" / f"{i:020}.json").read_bytes())
            assert i == pair["pair_number"] and len(pair["games"]) == 2
            move_count = len(pair["opening"]["moves"])
            capped = False
            for j, g in enumerate(pair["games"], 1):
                row = json.loads(next(src))
                assert (row["run"], row["number"], row["game"]) == (name, i, j)
                moves = g["turns"]
                assert row["turns"] == len(moves) and row["plies"] == move_count + len(moves)
                assert (
                    row["candidate"] == g["candidate_color"] and row["outcome"] == g["termination"]
                )
                end = g["termination"]
                kind = end["kind"]
                if kind == "cutoff":
                    assert row["plies"] == cap
                    capped = True
                else:
                    assert kind in {"adjudicated_win", "adjudicated_draw"}
                totals[kind] += 1
                totals["positions"] += len(moves)
                totals["tried"] += row["alternatives"]
                totals["wins"] += row["winning_positions"]
                totals["draws"] += row["drawing_positions"]
                seen = False
                last = 0
                for event in row["incidents"]:
                    hand = event["hand"]
                    assert last < hand <= len(moves)
                    last = hand
                    t = moves[hand - 1]
                    assert (event["move"], event["ply"]) == (
                        t["response"]["usi"],
                        hand + move_count,
                    )
                    side = t["side"]
                    assert event["evaluation"] == t["evaluation"] and event["side"] == side
                    role = "candidate" if side == row["candidate"] else "baseline"
                    if kind == "cutoff":
                        outcome = "cap"
                    elif kind == "adjudicated_draw":
                        outcome = "draw"
                    else:
                        outcome = "win" if end["winner"] == side else "loss"
                    draw = event["draw"]
                    if draw:
                        assert draw[0] != event["move"]
                        offers[outcome] += 1
                        if outcome in ("loss", "cap"):
                            draw_rows.append([i, j, hand, role, outcome, event["move"], *draw])
                    alt = event["win"]
                    if not alt:
                        continue
                    assert alt[0] != event["move"]
                    reasons[alt[1]] += 1
                    totals["royal"] += int(event["royal_win"])
                    totals["missed"] += 1
                    totals["missed_" + role] += 1
                    totals["missed_in_" + outcome] += 1
                    if seen:
                        continue
                    seen = True
                    results[outcome] += 1
                    totals["delay"] += len(moves) - hand
                    totals["delay_ns"] += sum(x["think_time_ns"] for x in moves[hand:])
                    if outcome != "win":
                        rare.append([i, j, hand, role, outcome, event["move"], *alt])
            assert capped == (pair["category"] is None)
        assert next(src, None) is None
    assert sum(reasons.values()) == totals["missed"]
    assert 0 <= totals["wins"] - totals["missed"] <= totals["adjudicated_win"]
    assert totals["missed_candidate"] + totals["missed_baseline"] == totals["missed"]
    assert totals["adjudicated_win"] + totals["adjudicated_draw"] + totals["cutoff"] == 2 * n
    return dict(
        name=name,
        rules=m["rules_source"],
        pairs=n,
        totals=totals,
        first=results,
        reasons=reasons,
        nonwins=rare,
        draws=offers,
        draw_cases=draw_rows,
    )


if __name__ == "__main__":
    for key in sys.argv[2:]:
        print(json.dumps(describe(Path(sys.argv[1]), key), allow_nan=False), flush=True)
