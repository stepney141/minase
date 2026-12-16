"""Replay changes in the sets of unresolved positions at equal limits."""

import json
from pathlib import Path
import runpy
import subprocess
import sys


def uncertain(file):
    out = {}
    for line in file.read_bytes().splitlines():
        r = json.loads(line)
        for turn, reason in r["open"]:
            k = (r["run"], r["pair"], r["game"], turn)
            assert k not in out
            out[k] = reason
    return out


def changes(earlier, current):
    for tag in ("c1", "c2"):
        left = uncertain(earlier / (tag + ".jsonl"))
        right = uncertain(current / tag / "again.jsonl")
        for key in sorted(left.keys() | right.keys()):
            if left.get(key) != right.get(key):
                assert {left.get(key), right.get(key)} == {None, "NodeBudget"}
                yield key, key in left, key in right


def check(base, engine, net, histories, pending, mb, budget, index):
    api = runpy.run_path(str(base / "direct-screlu-resignation/replay.py"))
    solve = runpy.run_path(str(base / "direct-screlu-uncertain-endings/verify.py"))[
        "recheck"
    ]
    with subprocess.Popen(
        [engine, "--protocol", "usi"],
        stdin=subprocess.PIPE,
        stdout=subprocess.PIPE,
        text=True,
    ) as p:
        try:
            api["setup"](p, net, 99999, mb)
            api["send"](p, "setoption name MateGoal value any", "isready")
            api["read"](p, "readyok")
            for key, side, moves, played in histories:
                answer = solve(p, api, moves, budget)
                stats = answer["stats"]
                if mb == 4:
                    assert (stats["verified"] == "unknown") == pending[key][index]
                print(
                    json.dumps(
                        dict(
                            key=key,
                            side=side,
                            played=played,
                            engine=index,
                            mb=mb,
                            budget=budget,
                            **answer,
                        )
                    ),
                    flush=True,
                )
        finally:
            if p.poll() is None:
                api["send"](p, "quit")
            if p.wait(timeout=20):
                raise ValueError(p.returncode)


def main(base, earlier, current, old, fixed, net):
    pending = {key: (a, b) for key, a, b in changes(earlier, current)}
    assert len(pending) == 7
    casefile = current / "differences.tsv"
    with casefile.open("x") as f:
        for key in pending:
            print(*key, sep="\t", file=f)
    load = runpy.run_path(str(base / "direct-screlu-mate-lines/lines.py"))["histories"]
    records = list(load(casefile, "lishogi"))
    assert len(records) == len(pending)
    for mb, amount in ((4, 1048576), (64, 8388608)):
        for index, engine in enumerate([old, fixed]):
            check(base, engine, net, records, pending, mb, amount, index)


if __name__ == "__main__":
    main(*map(Path, sys.argv[1:]))
