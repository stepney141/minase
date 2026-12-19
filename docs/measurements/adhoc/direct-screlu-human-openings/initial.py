"""Sensitivity to table size, budget and rules at the one initial position."""

import json
import runpy
import sys
from contextlib import ExitStack
from itertools import product
from pathlib import Path

HERE = Path(__file__).parent


def grid():
    spec = json.loads((HERE / "initial.json").read_bytes())
    return list(product(spec["rules"].items(), spec["hash"], spec["nodes"]))


def output(dest, label, mb, nodes, side):
    return dest / "initial" / f"{label}-{mb}-{nodes}-{side}.json"


def run(dest, base, networks, low, high):
    player = runpy.run_path(str(HERE / "play.py"))
    spec, _ = player["inputs"](dest)
    cfg = player["settings"](spec, networks)
    api = runpy.run_path(str(base / "direct-screlu-resignation/replay.py"))
    engine = runpy.run_path(str(base / "direct-screlu-vertical-exchange/choose.py"))["engine"]
    play = runpy.run_path(str(base / "direct-screlu-opening-files/continue.py"))["play"]
    jobs = grid()
    assert 0 <= low < high <= len(jobs) == 12
    (dest / "initial").mkdir(exist_ok=True)
    for j in range(low, high):
        (label, rules), mb, nodes = jobs[j]
        for side in (1, 0) if j % 2 == 0 else (0, 1):
            file = output(dest, label, mb, nodes, side)
            if file.exists():
                r = json.loads(file.read_bytes())
                assert (r["rules"], r["hash"], r["nodes"], r["side"]) == (rules, mb, nodes, side)
                assert r["moves"]
                continue
            with ExitStack() as stack:
                players = [stack.enter_context(engine(api, cfg[ix ^ side], rules)) for ix in (0, 1)]
                if mb != spec["hash"]:
                    assert mb == 256
                    for ix, p in enumerate(players):
                        api["send"](p, "setoption name USI_Hash value 256", "isready")
                        assert "info string network_sha256 " + cfg[ix ^ side][0]["net"] in api[
                            "read"
                        ](p, "readyok")
                        api["send"](p, "usinewgame")
                result = play(api, players, [], [], nodes, rules)
            assert result["moves"]
            with file.open("x") as f:
                json.dump(
                    dict(rules=rules, hash=mb, nodes=nodes, side=side, **result),
                    f,
                    separators=(",", ":"),
                )
        print(j, flush=True)


def first(a, b):
    for ply, (x, y) in enumerate(zip(a, b), 1):
        if x != y:
            return ply
    return None if a == b else min(len(a), len(b)) + 1


def report(dest, base, referee):
    score = runpy.run_path(str(HERE / "report.py"))["score"]
    verify = runpy.run_path(str(base / "direct-screlu-vertical-exchange/paired.py"))["verify"]
    results = []
    histories = {}
    lines = []
    assert len(list((dest / "initial").glob("*.json"))) == 24
    for (label, rules), mb, nodes in grid():
        row = []
        for side in (0, 1):
            r = json.loads(output(dest, label, mb, nodes, side).read_bytes())
            assert (r["rules"], r["hash"], r["nodes"], r["side"]) == (rules, mb, nodes, side)
            end, moves = r["status"], r["moves"]
            zero = r["depth_zero"] if "depth_zero" in r else []
            assert all(0 < z <= len(moves) for z in zero)
            key = label, mb, nodes, side
            assert key not in histories
            histories[key] = moves
            if label == "lishogi" and mb == 32 and nodes in (20000, 80000):
                other = json.loads((dest / str(nodes) / f"000-{side}.json").read_bytes())
                assert other.pop("index") == 0 and not other.pop("prefix")
                assert other == {k: v for k, v in r.items() if k not in ("hash", "rules")}
            lines.append(json.dumps(dict(rules=rules, status=end, moves=moves)))
            row.append(
                dict(
                    score=score(end, side),
                    status=end,
                    plies=len(moves),
                    zero=zero,
                    hash_change=first(moves, histories[label, 32, nodes, side]),
                    rule_change=first(moves, histories["lishogi", mb, nodes, side]),
                )
            )
        results.append(dict(label=label, mb=mb, nodes=nodes, black=row[0], white=row[1]))
    verify(lines, referee)
    print(json.dumps(dict(results=results, distinct=len({tuple(x) for x in histories.values()}))))


if __name__ == "__main__":
    assert __debug__
    if sys.argv[1] == "play":
        run(*map(Path, sys.argv[2:5]), *map(int, sys.argv[5:]))
    else:
        assert sys.argv[1] == "report"
        report(*map(Path, sys.argv[2:]))
