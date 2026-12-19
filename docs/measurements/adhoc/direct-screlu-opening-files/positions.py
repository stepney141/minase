"""Select blocked pieces before the 41st or 42nd move without using later moves."""

import json
import runpy
import subprocess
import sys
from hashlib import sha256
from pathlib import Path


def tag(item):
    return sha256(json.dumps(item, sort_keys=True).encode()).hexdigest()


def collect(root, api, run):
    games = runpy.run_path(str(root / "departures.py"))
    moves_of = runpy.run_path(str(root / "mobility.py"))
    squares = games["initial"](moves_of, api)
    inputs = []
    for idx, (moves, j) in enumerate(games["games"](api, run)):
        if len(moves) <= 40 + j:
            continue
        prefix = moves[: 40 + j]
        key = (run, 1 + idx // 2, j + 1)
        pieces = moves_of["observe"](api, prefix)[j]
        departures = games["departures"](prefix, api)
        targets = {}
        for (s, name), group in squares.items():
            if s != j or any(p in departures for p in group):
                continue
            assert pieces[name]["destinations"] == [0] * 10
            targets[name] = [str(f) + api["RANKS"][r] for (f, r), t in group.items() if t != "self"]
        if targets:
            assert len(set(m for g in targets.values() for m in g)) >= 4
            inputs.append(dict(key=key, side=j, moves=prefix, first=pieces, targets=targets))
    payload = "".join(json.dumps(r, separators=(",", ":")) + "\n" for r in inputs)
    *entries, check = subprocess.check_output(
        [root / "target/release/mobility", "L1,L2,P0,P3,R1,E1,E3"], text=True, input=payload
    ).splitlines()
    assert int(check.split()[0]) == len(inputs)
    for r, e in zip(inputs, entries, strict=True):
        quiet = []
        for second, k, f, n, blocked, _, shared, free, target, longest in json.loads(e):
            name = k + str(f)
            if name in r["targets"]:
                assert not second and (n, blocked, free, target) == (10, 10, 0, 0)
                assert (shared == 0) == (longest[2] == 10)
                if shared == 0:
                    quiet.append(name)
        r["quiet"] = quiet
        del r["first"]
        yield r


if __name__ == "__main__":
    root = Path(sys.argv[1])
    api = runpy.run_path(sys.argv[2])
    base = Path(sys.argv[3])
    all_rows = []
    for run in sys.argv[4:]:
        rows = list(collect(root, api, run))
        print(
            run,
            len(rows),
            sum(bool(row["quiet"]) for row in rows),
            len({row["key"][1] for row in rows if row["quiet"]}),
        )
        all_rows.extend(rows)
    with (base / "positions.jsonl").open("x") as f:
        for row in sorted(all_rows, key=lambda r: tag(r["key"])):
            print(json.dumps(row, separators=(",", ":")), file=f)
