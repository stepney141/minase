"""Revisit inconclusive questions with the same proof checker and more resources."""
import json
from pathlib import Path
import runpy
import subprocess
import sys


def main(source, module, engine, net, folder, previous, mb, budget):
    api = runpy.run_path(str(module))
    solve = runpy.run_path(str(source / "verify.py"))["solve"]
    targets = runpy.run_path(str(source / "clarify.py"))["targets"]
    results = [json.loads(s) for s in previous.read_text().splitlines()]
    with subprocess.Popen([engine, "--protocol", "usi"], stdin=subprocess.PIPE,
                          stdout=subprocess.PIPE, text=True) as p:
        try:
            api["setup"](p, net, 99999, mb)
            for (row, goal), prior in zip(targets(folder), results, strict=True):
                keys = ("run", "pair", "game", "hand")
                assert all(row[k] == prior[k] for k in keys) and prior["goal"] == goal
                if prior["status"] != "unknown":
                    print(json.dumps(prior, separators=(",", ":")), flush=True)
                    continue
                game_path = Path("data/matches") / row["run"] / "pairs" / f"{row['pair']:020}.json"
                pair = json.loads(game_path.read_bytes())
                game = pair["games"][row["game"] - 1]
                moves = [t["response"]["usi"] for t in game["turns"]]
                i = row["hand"] - 1
                assert goal == "any" and moves[i] == row["move"]
                history = pair["opening"]["moves"] + moves[:i]
                result = solve(p, api, history, goal, budget)
                out = {k: row[k] for k in keys}
                out.update(goal=goal, **result)
                print(json.dumps(out, separators=(",", ":")), flush=True)
        finally:
            if p.poll() is None:
                api["send"](p, "quit")
            if p.wait(timeout=20):
                raise RuntimeError(p.returncode)


if __name__ == "__main__":
    main(*map(Path, sys.argv[1:7]), *map(int, sys.argv[7:]))
