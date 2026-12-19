"""Collect all moves with a longer horizon than the available one- or three-ply wins."""
import json
from pathlib import Path
import sys


def index(file):
    games={}
    for line in file.open():
        pos=json.loads(line)
        key=pos["game"],pos["stage"]
        assert key not in games
        games[key]=pos
    return games


def main(d):
    search={name:index(d/(name+".jsonl")) for name in ("direct","before","gen3","trial")}
    games=index(d/"finishes.jsonl")
    classified=index(d/"classified.jsonl")
    count=0
    for key,pos in games.items():
        row=classified[key]
        choices={}
        for actor,data in search.items():
            response=data[key]
            move=response["best"]
            if not (row["one"] or row["three"]) or move in row["one"]+row["three"]:
                continue
            assert move not in row["lost"]
            choices.setdefault(move,{})[actor]=[response["unit"],response["score"]]
            count+=1
        if choices:
            print(json.dumps(dict(pos,choices=choices),separators=(",",":")))
    assert count==len(json.loads((d/"result.json").read_text())["end"]["misses"])


if __name__=="__main__":
    main(Path(sys.argv[1]))
