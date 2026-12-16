"""Replace the third generation's first move with the pawn push, then restart."""

from contextlib import ExitStack
import json
from pathlib import Path
import runpy
import sys

HERE = Path(__file__).resolve().parent


def cases(source):
    rows = []
    for n, line in enumerate(source.read_bytes().splitlines(), 1):
        z = json.loads(line)
        if z["G"][0][0] != z["push"]:
            rows.append((n, z))
    return rows


def run(base, nets, source, dest, tag, start, stop):
    setup = runpy.run_path(str(HERE / "openings.py"))["setup"]
    plan, api, engine, cfg = setup(base, nets)
    assert tag in plan["order"]
    replay = runpy.run_path(str(base / "direct-screlu-opening-files/continue.py"))
    rules = "L1,L2,P0,P3,R1,E1,E3"
    rows = cases(source)
    assert 0 <= start < stop <= len(rows)
    for i in range(start, stop):
        n, z = rows[i]
        moves = z["opening"]
        branches = [("actual", z["G"][0][0]), ("push", z["push"])]
        if i % 2:
            branches.reverse()
        for key, mv in branches:
            path = dest / f"{tag}-{n:03d}-{key}.json"
            assert not path.exists()
            with ExitStack() as stack:
                players = [
                    stack.enter_context(engine(api, cfg[k], rules))
                    for k in (tag if len(moves) % 2 == 0 else tag[::-1])
                ]
                result = replay["play"](api, players, moves, [mv], plan["nodes"], rules)
            assert result["moves"][0] == mv
            with path.open("x") as f:
                json.dump(
                    dict(n=n, tag=tag, key=key, opening=moves, **result), f, separators=(",", ":")
                )
            print(tag, n, key, len(result["moves"]), result["status"], flush=True)


if __name__ == "__main__":
    base, nets, source, dest, tag, start, stop = sys.argv[1:]
    run(Path(base), Path(nets), Path(source), Path(dest), tag, int(start), int(stop))
