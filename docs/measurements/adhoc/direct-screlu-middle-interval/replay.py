"""Check the two boundaries, the original one-move lines and every final result."""

import json
import runpy
import sys
from pathlib import Path


def main(base, games, ratings, prior, destination, referee, n):
    assert __debug__ and 0 < n <= 796
    lib = runpy.run_path(str(Path(__file__).with_name("play.py")))
    plan = lib["PLAN"]
    _, cases, old = lib["inputs"](base, games, ratings, prior)
    verify = runpy.run_path(str(base / "direct-screlu-vertical-exchange/paired.py"))["verify"]
    result = runpy.run_path(str(base / "direct-screlu-one-move/replay.py"))["result"]
    records = destination / "records"
    if n == 796:
        assert len(list(records.glob("*.json"))) == n
    pending = []

    def check(moves, status, rules):
        pending.append(json.dumps({"moves": moves, "status": status, "rules": rules}))
        if len(pending) == 64:
            verify(pending, referee)
            pending.clear()

    for i, (key, task, choices) in enumerate(cases[:n]):
        name = f"{i:03d}.json"
        row = json.loads((records / name).read_bytes())
        one = json.loads((prior / "records" / name).read_bytes())
        assert key == one["key"] == row["key"] and one["moves"] == choices
        assert set(row["games"]) == set(plan["labels"])
        prefix = task["moves"]
        histories, scores = {}, []

        def register(moves, status):
            check(prefix + moves, status, task["rules"])
            value = result({"moves": moves, "status": status}, task["side"], prefix)
            idx = histories.setdefault(tuple(moves), len(histories))
            if idx == len(scores):
                scores.append(value)
            assert scores[idx] == value
            return idx

        once = {}
        for move, game in one["games"].items():
            assert game["moves"][0] == move
            idx = register(game["moves"], game["status"])
            assert scores[idx] == old[i]["scores"][move]
            once[move] = idx
        assert set(once) == set(choices.values())
        data = {"key": key, "scores": scores, "one": {}, "sixty": {}, "ended": []}
        turns = zero = 0
        for label in plan["labels"]:
            game = row["games"][label]
            part = game["moves"]
            assert part[0] == choices[label] and len(part) <= plan["plies"]
            data["one"][label] = once[part[0]]
            start = len(prefix)
            split = start + len(part)
            missed = game["zero"]
            assert all(start < v <= split for v in missed)
            if game["status"] == "ongoing":
                assert len(part) == plan["plies"]
                rest = game["rest"]
                # The referee requires the position before every move to be ongoing.
                assert rest["moves"]
                moves, status = part + rest["moves"], rest["status"]
                if "depth_zero" in rest:
                    assert all(split < v <= start + len(moves) for v in rest["depth_zero"])
                    missed = missed + rest["depth_zero"]
            else:
                assert "rest" not in game
                data["ended"].append(label)
                moves, status = part, game["status"]
            assert sorted(set(missed)) == missed
            zero += len(missed)
            turns += len(moves)
            data["sixty"][label] = register(moves, status)
        print(json.dumps(dict(data, turns=turns, zero=zero), separators=(",", ":")))
    if pending:
        verify(pending, referee)


if __name__ == "__main__":
    main(*map(Path, sys.argv[1:7]), int(sys.argv[7]))
