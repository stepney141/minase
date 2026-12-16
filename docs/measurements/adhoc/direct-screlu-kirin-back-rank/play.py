"""Play the actual retreat and the first alternative with identical settings."""

import json
import runpy
import sys
from contextlib import ExitStack
from pathlib import Path


def run(folder, mod, tools, limit, first, last):
    root = runpy.run_path(str(tools / "roots.py"))
    play = runpy.run_path(str(tools / "continue.py"))["play"]
    api = runpy.run_path(str(mod))
    cfg = root["config"](folder)
    assert limit in cfg[0]["limits"]
    rows = [json.loads(line) for line in (folder / "turns.jsonl").read_bytes().splitlines()]
    assert len(rows) == 190 and 0 <= first < last <= len(rows)
    out = folder / str(limit)
    out.mkdir(exist_ok=True)
    for i in range(first, last):
        entry = rows[i]
        assert entry["index"] == i
        for label in ("alternative", "original") if i % 2 == 0 else ("original", "alternative"):
            f = out / f"{i:04d}-{label}.json"
            move = entry[label]
            if f.exists():
                previous = json.loads(f.read_bytes())
                assert previous["limit"] == limit and previous["key"] == entry["key"]
                assert previous["label"] == label and previous["moves"][0] == move
                continue
            with ExitStack() as stack:
                players = [stack.enter_context(root["player"](api, cfg, False)) for _ in range(2)]
                result = play(api, players, entry["moves"], [move], limit, "L1,L2,P0,P3,R1,E1,E3")
            with f.open("x") as dst:
                json.dump(
                    dict(limit=limit, label=label, key=entry["key"], **result),
                    dst,
                    separators=(",", ":"),
                )
        print(i, flush=True)


if __name__ == "__main__":
    run(*map(Path, sys.argv[1:4]), *map(int, sys.argv[4:]))
