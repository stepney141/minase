"""Check what the two ordinary searches play on a proved opportunity in their own match."""
from collections import Counter
import json
from pathlib import Path
import runpy
import subprocess
import sys


def compare(api, mate, engine, net, run, k, j, h, moves):
    solve = runpy.run_path(str(mate / "verify.py"))["solve"]
    outcomes = runpy.run_path(str(mate / "choices.py"))["outcomes"]
    pair = json.loads((Path("data/matches",run,"pairs")/f"{k:020}.json").read_bytes())
    game = pair["games"][j-1]
    turns = game["turns"]
    actor = turns[h-1]["side"]
    history = pair["opening"]["moves"] + [t["response"]["usi"] for t in turns[:h-1]]
    assert actor != game["termination"].get("winner")
    with subprocess.Popen([engine, "--protocol", "usi"], stdin=subprocess.PIPE,
                          stdout=subprocess.PIPE, text=True) as p:
        try:
            api["setup"](p, net, 99999, 4)
            proof = solve(p, api, history, "shortest", 1000000)
            assert proof["status"] == "mate"
            for move in moves:
                trial = outcomes(api, solve, p, history, move, actor, 1000000)
                freq = Counter(r["status"] for r in trial["defenses"].values())
                print(json.dumps(dict(actor=actor, hand=h, move=move, proof=proof,
                                      status=freq, **trial), separators=(",", ":")), flush=True)
        finally:
            if p.poll() is None:
                api["send"](p, "quit")
            if p.wait(timeout=20):
                raise ValueError(p.returncode)


if __name__ == "__main__":
    compare(runpy.run_path(sys.argv[1]), *map(Path, sys.argv[2:5]), sys.argv[5], *map(int, sys.argv[6:9]), sys.argv[9:])
