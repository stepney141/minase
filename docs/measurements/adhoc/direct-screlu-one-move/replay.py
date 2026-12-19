"""Replay the full histories and extract one counterfactual score per distinct move."""

import json
import runpy
import sys
from collections import Counter
from pathlib import Path


def result(game, side, prefix):
    text = game["status"]
    trace = game["moves"]
    assert trace and len(prefix) + len(trace) <= 4096
    if "depth_zero" in game:
        missing = game["depth_zero"]
        assert sorted(set(missing)) == missing
        assert all(len(prefix) + 2 <= v <= len(prefix) + len(trace) for v in missing)
    if text == "ongoing":
        assert len(prefix) + len(trace) == 4096
        return None
    if text.startswith("draw "):
        return 0.5
    ending, color, _ = text.split()
    assert ending == "win" and color in ("black", "white")
    return int(color == ("black", "white")[side])


def main(base, games, ratings, destination, referee, n):
    assert __debug__ and 0 < n <= 796
    verify = runpy.run_path(str(base / "direct-screlu-vertical-exchange/paired.py"))["verify"]
    library = runpy.run_path(str(Path(__file__).with_name("play.py")))
    cases = library["tasks"](base, games, ratings, destination)
    count = Counter()
    records = destination / "records"
    if n == 796:
        assert len(list(records.glob("*.json"))) == n
    lines = []
    seen = set()
    for i, (expected, pos, picks) in enumerate(cases[:n]):
        row = json.loads((records / f"{i:03d}.json").read_bytes())
        assert row["key"] == expected and row["moves"] == picks
        number, leg, branch, follow = expected
        assert (number, leg, branch) not in seen
        seen.add((number, leg, branch))
        assert leg in (1, 2) and branch in "GC" and follow in "GC"
        assert pos["side"] == 2 - leg
        count[leg, branch, follow] += 1
        table = row["games"]
        assert set(table) == set(picks.values())
        scores = {}
        turns = zero = 0
        for move, game in table.items():
            trace = game["moves"]
            assert trace[0] == move
            scores[move] = result(game, pos["side"], pos["moves"])
            turns += len(trace) - 1
            if "depth_zero" in game:
                zero += len(game["depth_zero"])
            lines.append(
                json.dumps(
                    {
                        "moves": pos["moves"] + trace,
                        "status": game["status"],
                        "rules": pos["rules"],
                    },
                    separators=(",", ":"),
                )
            )
            if len(lines) == 80:
                verify(lines, referee)
                lines.clear()
        print(
            json.dumps(
                {"key": expected, "choices": picks, "scores": scores, "turns": turns, "zero": zero},
                separators=(",", ":"),
            )
        )
    if lines:
        verify(lines, referee)
    if n == 796:
        assert {k[0] for k in seen} == set(range(1, 201)) - {89}
        assert sorted(count.values()) == [99] * 4 + [100] * 4


if __name__ == "__main__":
    main(*map(Path, sys.argv[1:6]), int(sys.argv[6]))
