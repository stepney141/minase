"""Check the winning player's counts and identify the first possible finish of each game."""
from collections import Counter, defaultdict
import json
from pathlib import Path
import sys


def main(records, pilot, *specs):
    initial = {}
    for line in pilot.read_text().splitlines():
        r = json.loads(line)
        initial[r["run"], r["pair"], r["game"]] = r
    stats = defaultdict(Counter)
    choices = Counter()
    examples = []
    with records.open() as f:
        for spec in specs:
            name, n = spec.split("=")
            folder = Path("data/matches") / name / "pairs"
            c = stats[name]
            for k in range(1, int(n)+1):
                p = json.loads((folder / f"{k:020}.json").read_text())
                assert k == p["pair_number"]
                if p["category"] is None:
                    continue
                for j, game in enumerate(p["games"], 1):
                    turns, result = game["turns"], game["termination"]
                    if result["kind"] == "adjudicated_draw":
                        c["draws"] += 1
                        continue
                    assert result["kind"] == "adjudicated_win"
                    r = json.loads(next(f))
                    key = name, k, j
                    assert key == (r["run"], r["pair"], r["game"])
                    if key in initial:
                        assert initial.pop(key) == r
                    winner = result["winner"]
                    role = "candidate" if winner == game["candidate_color"] else "baseline"
                    assert sum(t["side"] == winner for t in turns) == r["positions"]
                    assert r["tested"] >= r["positions"]
                    c["games"] += 1
                    c["positions"] += r["positions"]
                    c["tested"] += r["tested"]
                    c["turns_in_decisive_games"] += len(turns)
                    c["clock_ns"] += sum(step["think_time_ns"] for step in turns)
                    c["winner_ns"] += sum(step["think_time_ns"] for step in turns if step["side"] == winner)
                    c["finished_by_winner"] += turns[-1]["side"] == winner
                    c["turns_with_a_win"] += len(r["wins"])
                    assert sum(y["chosen"] for y in r["wins"]) == (turns[-1]["side"] == winner)
                    missed = 0
                    for y in r["wins"]:
                        i = y["hand"]
                        t = turns[i-1]
                        assert t["side"] == winner
                        alternatives = dict(y["choices"])
                        assert alternatives and len(alternatives) == len(y["choices"])
                        move = t["response"]["usi"]
                        if y["chosen"]:
                            assert i == len(turns) and alternatives[move] == result["reason"]
                            continue
                        assert i < len(turns) and move not in alternatives
                        missed += 1
                        c["misses"] += 1
                        c[t["evaluation"]["score"]["kind"] if t["evaluation"] else "missing"] += 1
                        c[role + "_misses"] += 1
                        choices[tuple(sorted(set(alternatives.values())))] += 1
                        if missed == 1:
                            c["missed_games"] += 1
                            c["remaining_turns"] += len(turns)-i
                            c["remaining_clock_ns"] += sum(step["think_time_ns"] for step in turns[i:])
                            c["remaining_winner_ns"] += sum(
                                step["think_time_ns"] for step in turns[i:] if step["side"] == winner)
                        examples.append(dict(run=name, pair=k, game=j, hand=i, remaining=len(turns)-i,
                                             engine=role, played=move, choices=alternatives,
                                             evaluation=t["evaluation"], end=result["reason"]))
        assert not f.read() and not initial
    print(json.dumps(dict(per_run=stats, overall=sum(stats.values(), Counter()),
                          missed_wins={",".join(key):n for key, n in choices.items()},
                          examples=examples), indent=2))


if __name__ == "__main__":
    main(Path(sys.argv[1]), Path(sys.argv[2]), *sys.argv[3:])
