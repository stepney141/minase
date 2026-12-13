"""Count direct alternatives by game. Tally both games of discarded pairs separately."""
from collections import Counter, defaultdict
import json
from pathlib import Path
from statistics import median
import sys


def count_games(paths):
    seen = set()
    total = defaultdict(Counter)
    cases = defaultdict(list)
    discarded = set()
    delays = []
    for path in paths:
        for line in Path(path).read_text().splitlines():
            row = json.loads(line)
            if row["outcome"]["kind"] == "cutoff":
                discarded.add((row["run"], row["number"]))
                print("cutoff", row["run"], row["number"], row["game"], row["cutoff_gap"])
    for path in paths:
        for line in Path(path).read_text().splitlines():
            row = json.loads(line)
            run = row["run"]
            key = run, row["number"], row["game"]
            if key in seen:
                raise ValueError(key)
            seen.add(key)
            outcome = row["outcome"]
            if key[:2] in discarded:
                run += " (discarded pair)"
            c = total[run]
            c.update({"games": 1, ("cutoff" if outcome["kind"] == "cutoff" else outcome["reason"]): 1})
            for name in ("turns", "alternatives", "winning_positions", "drawing_positions", "exposed"):
                c[name] += row[name]
            for flag in ("any_missed_win", "win_not_converted", "draw_declined_and_lost",
                         "offered_avoidable_royal", "avoidable_immediate_loss"):
                c[flag] += 0
            if key[:2] not in discarded:
                first = next((t for t in row["incidents"] if t["win"]), None)
                if first is not None and first["side"] == outcome.get("winner"):
                    delays.append((row["turns"] - first["hand"], key, first))
                if outcome["reason"] == "RoyalCapture" and row["exposed"] == 0:
                    print("immediate royal capture", key, row["turns"], "turns")
            flags = set()
            for event in row["incidents"]:
                eventual = outcome.get("winner")
                player = event["side"]
                role = "candidate" if player == row["candidate"] else "baseline"
                lost = eventual is not None and eventual != player
                flags_for_turn = set()
                if event["win"]:
                    c["missed_win_moves"] += 1
                    c["missed_" + event["win"][1]] += 1
                    c["missed_" + role] += 1
                    c["missed_royal_moves"] += int(event["royal_win"])
                    flags.add("any_missed_win")
                    if outcome["kind"] == "cutoff":
                        flags_for_turn.add("win_in_cutoff_game")
                    elif eventual != player:
                        flags_for_turn.add("win_not_converted")
                if event["draw"] and lost:
                    flags_for_turn.add("draw_declined_and_lost")
                if event["exposed"] and event["avoids_royal_capture"]:
                    flags_for_turn.add("offered_avoidable_royal")
                if event["lost_now"] and event["avoids_royal_capture"]:
                    flags_for_turn.add("avoidable_immediate_loss")
                for flag in sorted(flags_for_turn):
                    cases[flag, run].append((key[1:], role, event))
                flags.update(flags_for_turn)
            c.update(sorted(flags))
    if delays:
        print(len(delays), "games; median delay", median(n for n, _, _ in delays))
        print("longest delay", max(delays))
    for run, values in total.items():
        print(run, dict(values))
    for discarded_pairs in (False, True):
        c = sum((v for k, v in total.items() if k.endswith(" (discarded pair)") == discarded_pairs), Counter())
        print("sum, discarded =", discarded_pairs, dict(c))
    for (flag, run), rows in cases.items():
        print(flag, run, len(rows), rows[:2])


if __name__ == "__main__":
    count_games(sys.argv[1:])
