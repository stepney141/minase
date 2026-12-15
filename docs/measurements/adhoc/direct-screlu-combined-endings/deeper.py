"""Revisit specified turns of the game with a larger mate search budget."""

import json
import runpy
import subprocess
import sys
from pathlib import Path


def main(src, engine, net, folder, pair, index, mb, budget, goal, hands):
    name = folder.name
    raw = Path("data/matches", name)
    assert json.loads((raw / "manifest.json").read_bytes())["rules_source"] == "lishogi"
    data = json.loads((raw / "pairs" / f"{pair:020}.json").read_bytes())
    game = data["games"][index - 1]
    turns = game["turns"]
    moves = [t["response"]["usi"] for t in turns]
    api = runpy.run_path(str(src / "direct-screlu-resignation/replay.py"))
    solve = runpy.run_path(str(src / "direct-screlu-checking-wins/verify.py"))["solve"]
    assert goal in ("any", "shortest")
    assert index in (1, 2) and hands and len(hands) == len(set(hands))
    with subprocess.Popen(
        [engine, "--protocol", "usi"], text=True, stdin=subprocess.PIPE, stdout=subprocess.PIPE
    ) as p:
        try:
            api["setup"](p, net, 99999, mb)
            for i in hands:
                assert 1 <= i <= len(turns) and turns[i - 1]["side"] != game["termination"].get(
                    "winner"
                )
                history = data["opening"]["moves"] + moves[: i - 1]
                answer = solve(p, api, history, goal, budget)
                print(
                    json.dumps(
                        dict(
                            run=name,
                            pair=pair,
                            game=index,
                            hand=i,
                            goal=goal,
                            hash_mb=mb,
                            budget=budget,
                            actual=moves[i - 1],
                            **answer,
                        )
                    ),
                    flush=True,
                )
        finally:
            if p.poll() is None:
                api["send"](p, "quit")
            if p.wait(timeout=20):
                raise RuntimeError(p.returncode)


if __name__ == "__main__":
    main(
        *map(Path, sys.argv[1:5]),
        *map(int, sys.argv[5:9]),
        sys.argv[9],
        list(map(int, sys.argv[10:])),
    )
