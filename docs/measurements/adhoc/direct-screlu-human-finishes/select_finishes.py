"""Collect the last, third-last and fifth-last decisions in human games won on the board."""
from hashlib import sha256
import json
from pathlib import Path
import subprocess
import sys


def select(file):
    assert sha256(file.read_bytes()).hexdigest()=="58bbec58dd05005f697999a1555039c76399944ea14dea0030c4d37040834b5f"
    labels=("sente", "gote")
    ids=set()
    for line in file.read_text().splitlines():
        game=json.loads(line)
        if "initialSfen" in game or not game.get("moves") or game["variant"]!="chushogi":
            continue
        players=[game["players"][s] for s in labels]
        if any("user" not in p or "aiLevel" in p or p["user"].get("title")=="BOT" for p in players):
            continue
        moves=game["moves"].split()
        if len(moves)<60:
            continue
        assert game["id"] not in ids
        ids.add(game["id"])
        if game["status"] not in ("royalsLost", "bareKing"):
            continue
        winner=labels.index(game["winner"])
        for distance in (1,3,5):
            n=len(moves)-distance
            yield dict(game=len(ids),stage=distance,player=n%2,winner=winner,
                       status=game["status"],moves=" ".join(moves[:n]),played=moves[n])
    assert len(ids)==6495


def main(file, inputs, replay):
    checks={r["game"]:r for r in map(json.loads,inputs.read_text().splitlines())
            if r["stage"]==40 and r["status"] in ("royalsLost","bareKing")}
    rows=list(select(file))
    assert len(rows)==3*len(checks)==4656
    assert set(checks)=={r["game"] for r in rows}
    for r in rows:
        ref=checks[r["game"]]
        assert (ref["player"]==r["winner"])==ref["outcome"]
        assert r["status"]==ref["status"]
        assert r["moves"].startswith(ref["moves"]+" "+ref["played"]+" ")
    source="".join(r["moves"]+" "+r["played"]+"\n" for r in rows)
    output=subprocess.run([replay],input=source,capture_output=True,check=True,text=True)
    if output.stderr:
        raise ValueError(output.stderr)
    for r, line in zip(rows,output.stdout.splitlines(),strict=True):
        if line.startswith("error "):
            print(r["game"], r["stage"], line, file=sys.stderr)
            raise ValueError(line)
        tag,move,board,turn=line.split()
        assert tag=="ok" and turn=="bw"[r["player"]]
        print(json.dumps(dict(r,move=move,board=board),separators=(",",":")))


if __name__=="__main__":
    main(*map(Path,sys.argv[1:]))
