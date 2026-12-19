"""Vary only the weights for the side to move, from the first unrestricted move onward."""

import json
import runpy
import sys
from contextlib import ExitStack
from pathlib import Path


def run(folder, src, api, base, dest, low, high):
    tools = Path(__file__).parent
    plan = json.loads((tools / "unforced.json").read_bytes())
    cfg, turns, request, engine, nets = runpy.run_path(str(tools / "moves.py"))["inputs"](
        folder, src, api, base / "direct-screlu-vertical-exchange/choose.py"
    )
    play = runpy.run_path(str(base / "direct-screlu-opening-files/continue.py"))["play"]
    limit = plan["nodes"]
    roots = [json.loads(r) for r in (folder / f"roots-{limit}.jsonl").open()]
    assert len(roots) == len(turns) and 0 <= low < high <= len(turns)
    dest.mkdir(exist_ok=True)
    for i in range(low, high):
        entry = turns[i]
        assert roots[i]["index"] == entry["index"] == i
        side = entry["side"]
        assert side == len(entry["moves"]) % 2
        for label in ("variant", "source") if i % 2 == 0 else ("source", "variant"):
            path = dest / f"{i:04}-{label}.json"
            ids = [plan["opponent"]] * 2
            ids[side] = label
            key = dict(index=i, key=entry["key"], nets=[cfg[k] for k in ids], limit=limit)
            expected = roots[i][label]["move"]
            if path.exists():
                r = json.loads(path.read_bytes())
                assert all(r[k] == v for k, v in key.items()) and r["moves"][0] == expected
                continue
            with ExitStack() as stack:
                players = [stack.enter_context(engine(request, nets[k], cfg["rules"])) for k in ids]
                result = play(request, players, entry["moves"], [], limit, cfg["rules"])
            assert result["moves"][0] == expected
            with path.open("x") as output:
                json.dump({**key, **result}, output, separators=(",", ":"))
        print(i, flush=True)


if __name__ == "__main__":
    run(*map(Path, sys.argv[1:6]), *map(int, sys.argv[6:]))
