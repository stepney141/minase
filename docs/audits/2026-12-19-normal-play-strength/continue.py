"""Continue the recorded move and every alternative surviving the next five replies."""
import json
from pathlib import Path
import runpy
import sys


def choices(file):
    for line in file.read_text().splitlines():
        event = json.loads(line)
        if "defense" not in event["facts"]:
            continue
        folder = Path(event["folder"])
        if folder.parent != Path("data/matches"):
            raise ValueError(folder)
        number = event["pair"]
        pair = json.loads((folder / "pairs" / f"{number:020}.json").read_bytes())
        hand = event["ply"] - len(pair["opening"]["moves"])
        moves = [event["move"], *event["facts"]["defense"]["avoiding"][2]]
        if len(moves) != len(set(moves)):
            raise ValueError(event)
        entry = pair["games"][event["game"] - 1]
        if (entry["turns"][hand - 1]["response"]["usi"] != moves[0]
                or entry["termination"]["kind"] != "adjudicated_win"
                or entry["termination"]["winner"] == event["side"]):
            raise ValueError(event)
        prefix = pair["opening"]["moves"] + [t["response"]["usi"] for t in entry["turns"][:hand - 1]]
        yield event, moves, prefix


if __name__ == "__main__":
    base, engine, network, source = map(Path, sys.argv[1:])
    usi = runpy.run_path(str(base / "direct-screlu-human-games/measure.py"))
    play = runpy.run_path(str(base / "direct-screlu-short-wins/continue.py"))["play"]
    nets = dict(black=network, white=network)
    for case, options, prefix in choices(source):
        for move in options:
            for nodes in (20000, 80000):
                cold, state, trace = play(usi, engine, nets, prefix.copy(), move, nodes)
                row = dict(run=case["folder"], pair=case["pair"], game=case["game"],
                           ply=case["ply"], side=case["side"], actual=options[0], selected=move,
                           nodes=nodes, cold=cold, status=state, trace=trace)
                print(json.dumps(row, separators=(",", ":")), flush=True)
