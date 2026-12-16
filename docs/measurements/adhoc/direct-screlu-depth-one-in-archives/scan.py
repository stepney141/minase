"""Count all interrupted first iterations and bound their contribution by game."""
import json
from pathlib import Path
import sys


def score(game):
    end = game["termination"]
    if end["kind"] == "cutoff":
        return None
    if end["kind"] == "adjudicated_draw":
        return 0.5
    assert end["kind"] == "adjudicated_win" and end["winner"] in ("black", "white")
    return int(end["winner"] == game["candidate_color"])


def inspect(plan, tag):
    root = Path("data/matches") / plan["folders"][tag]
    turns = 0
    cases, scores, free, actual = [], [], [], []
    for n in range(1, 201):
        p = json.loads((root / "pairs" / f"{n:020d}.json").read_bytes())
        assert p["pair_number"] == n
        k = len(p["opening"]["moves"])
        assert 8 <= k <= 12
        pair = []
        for game, color, side in zip(p["games"], ["black", "white"], [1, 2], strict=True):
            assert game["candidate_color"] == color
            s = score(game)
            pair.append(s)
            row = []
            turns += len(game["turns"])
            for ply, turn in enumerate(game["turns"], k + 1):
                if turn["evaluation"] is not None:
                    continue
                assert turn["stop_reason"] == "nodes" and turn["completed_time_ms"] is None
                assert turn["side"] == ("white", "black")[ply % 2]
                row.append(dict(ply=ply, player=int(turn["side"] != color),
                                best=turn["response"]["usi"]))
            if row:
                cases.append(dict(n=n, game=side, primary=s, targets=row))
            free.append(None if row else s)
        assert p["category"] == (None if None in pair else sum(pair) * 2)
        scores.extend(pair)
        if None not in pair:
            actual.extend(pair)
    assert len(free) == len(scores) == 400
    def bounds(data):
        return [sum(x if x is not None else b for x in data) / 400 for b in (0, 1)]
    return dict(turns=turns, cases=cases, original=bounds(scores), unrestricted=bounds(free),
                score=sum(actual) / len(actual), valid=len(actual) // 2)


if __name__ == "__main__":
    config = json.loads(Path(sys.argv[1]).read_bytes())
    tags = [config["existing"], *config["new_runs"]]
    assert __debug__ and len(set(tags)) == len(tags) == 42
    print(json.dumps({tag:inspect(config, tag) for tag in tags}, indent=2))
