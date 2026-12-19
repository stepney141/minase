"""Check all continuations against the referee, including the moves before each decision."""
import json
from collections import Counter
from pathlib import Path
import runpy
import subprocess
import sys


def verify(referee, source, played):
    choose = runpy.run_path(str(Path(__file__).with_name("continue.py")))["choices"]
    counts, cold = Counter(), {}
    n = plies = 0
    with played.open() as stream, subprocess.Popen(
        [referee], text=True, stdin=subprocess.PIPE, stdout=subprocess.PIPE
    ) as proc:
        seen = set()
        for case, options, prefix in choose(source):
            key = case["folder"], case["pair"], case["game"]
            assert key not in seen
            seen.add(key)
            two, four, six = case["facts"]["defense"]["avoiding"]
            assert two and set(six) <= set(four) <= set(two)
            assert bool(four) == bool(six) and options == [case["move"], *six]
            rules = json.loads((Path(case["folder"]) / "manifest.json").read_bytes())["canonical_rules"]
            assert ",".join(rules) == "L1,L2,P0,P3,R1,E1,E3"
            for move in options:
                for nodes in (20000, 80000):
                    row = json.loads(next(stream))
                    assert row["run"] == case["folder"]
                    for key in ("pair", "game", "ply", "side"):
                        assert row[key] == case[key]
                    assert row["selected"] == move and row["actual"] == case["move"]
                    assert row["nodes"] == nodes
                    trial = (row["run"], row["pair"], row["game"], row["ply"], nodes)
                    assert row["cold"] == cold.setdefault(trial, row["cold"])
                    moves = prefix + [move] + [r[0] for r in row["trace"]]
                    status = row["status"]
                    print(json.dumps(dict(rules=",".join(rules), status=status, moves=moves)), file=proc.stdin)
                    kind = status.split()
                    assert kind[0] in ("win", "draw")
                    result = kind[0]
                    if result == "win" and kind[1] != row["side"]:
                        result = "loss"
                    name = "forced" if not four else ("recorded" if move == row["actual"] else "alternative")
                    counts[f"{name}_{nodes}_{result}"] += 1
                    n += 1
                    plies += len(moves)
        assert len(seen) == 8 and n == 58 and next(stream, None) is None
        proc.stdin.close()
        assert proc.stdout.read().split() == [str(n), str(plies)]
        assert proc.wait() == 0
    expected = {f"{group}_{nodes}_loss": size
                for group, size in (("forced", 4), ("recorded", 4), ("alternative", 21))
                for nodes in (20000, 80000)}
    assert counts == expected, counts
    return dict(games=n, plies=plies, results=dict(counts))


if __name__ == "__main__":
    assert __debug__
    print(json.dumps(verify(*map(Path, sys.argv[1:]))))
