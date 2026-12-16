"""Probe checking wins after every reply to choices not proved to win within seven plies."""
import json
from pathlib import Path
import runpy
import subprocess
import sys


def read_rows(path):
    return [json.loads(line) for line in path.read_text().splitlines()]


def measure(p, api, solve, row, move, limit):
    send, read = api["send"], api["read"]
    pos = row["moves"].split() + [move]
    assert row["player"] == row["winner"] and move in row["choices"]
    send(p, "usinewgame", "position startpos moves " + " ".join(pos), "state", "moves")
    state, legal = read(p, "moves ")
    assert state.endswith(" status ongoing")
    replies = legal.split()[1:]
    assert len(set(replies)) == len(replies) > 0
    result = {}
    for reply in replies:
        line = pos + [reply]
        send(p, "usinewgame", "position startpos moves " + " ".join(line), "state")
        status, = read(p, "state ")
        end = status.split(" status ")[1]
        if end == "ongoing":
            outcome = solve(p, api, line, "any", limit)
        else:
            outcome = dict(status=end)
        result[reply] = outcome
    return dict(game=row["game"], stage=row["stage"], choice=move, winner=row["winner"], replies=result)


def main(directory, module, solver, engine, net, budget):
    api = runpy.run_path(str(module))
    solve = runpy.run_path(str(solver))["solve"]
    picks = {(r["game"], r["stage"]):r for r in read_rows(directory/"picks.jsonl")}
    cases = [r for r in read_rows(directory/"seven.jsonl") if not r["seven"]]
    assert len(cases) == 8
    with subprocess.Popen([engine, "--protocol", "usi"], stdin=subprocess.PIPE,
                          stdout=subprocess.PIPE, text=True) as p:
        try:
            api["setup"](p, net, 99999, 4)
            for item in cases:
                row = picks[item["game"], item["stage"]]
                result = measure(p, api, solve, row, item["move"], budget)
                print(json.dumps(result, separators=(",",":")), flush=True)
        finally:
            if p.poll() is None:
                api["send"](p, "quit")
            if p.wait(timeout=20):
                raise RuntimeError(p.returncode)


if __name__ == "__main__":
    main(*map(Path, sys.argv[1:6]), int(sys.argv[6]))
