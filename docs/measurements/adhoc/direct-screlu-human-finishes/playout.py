"""Replay the eight unproved moves with the corrected evaluation on both sides."""
import json
from pathlib import Path
import runpy
import sys


def read(path):
    return [json.loads(line) for line in path.read_text().splitlines()]


def main(directory, driver, module, engine, net):
    usi = runpy.run_path(str(driver))
    play = runpy.run_path(str(module))["play"]
    cases = {(r["game"], r["stage"]): r for r in read(directory/"picks.jsonl")}
    records = [r for r in read(directory/"seven.jsonl") if not r["seven"]]
    assert len(records) == 8
    for item in records:
        row = cases[item["game"], item["stage"]]
        move = item["move"]
        assert row["player"] == row["winner"] and move in row["choices"]
        for nodes in (20000, 80000):
            cold, end, trace = play(usi, engine, net, row["moves"].split(), move, nodes)
            if nodes == 20000 and "direct" in item["actors"]:
                assert cold[0] == move
            result = dict(game=row["game"], stage=row["stage"], move=move,
                          winner=("black","white")[row["winner"]], nodes=nodes, cold=cold,
                          end=end, plies=len(trace), trace=trace)
            print(json.dumps(result, separators=(",",":")), flush=True)


if __name__ == "__main__":
    main(*map(Path, sys.argv[1:]))
