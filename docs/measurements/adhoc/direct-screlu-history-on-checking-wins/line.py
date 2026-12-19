"""After 9g9i+, retest the replies that prevent a checking-only continuation."""
from collections import Counter
import json
from pathlib import Path
import runpy
import subprocess
import sys


def main(src,exe,net,folder):
    api=runpy.run_path(str(src/"direct-screlu-resignation/replay.py"))
    mate=src/"direct-screlu-checking-wins"
    solve=runpy.run_path(str(mate/"verify.py"))["solve"]
    outcomes=runpy.run_path(str(mate/"choices.py"))["outcomes"]
    study=runpy.run_path(str(Path(__file__).with_name("measure.py")))
    key,moves=list(study["positions"]())[15]
    assert key[1:]==(356,1,328)
    rows=[json.loads(s) for p in folder.glob("mate-*.jsonl") for s in p.read_bytes().splitlines()]
    action,=[r for r in rows if r["index"]==16 and r["move"]=="9g9i+"]
    assert key==tuple(action["key"])
    defenses=action["defenses"]
    assert Counter(r["status"] for r in defenses.values())=={"mate":106,"nomate":2}
    actor="white" if len(moves)%2 else "black"
    for move,proof in defenses.items():
        if proof["status"]=="mate":
            continue
        position=moves+[action["move"],move]
        first,=api["search"](exe,net,[(position,"nodes 2000000")],99999)
        selected=first["best"]
        print(json.dumps(dict(reply=move,step="ordinary",**first)),flush=True)
        with subprocess.Popen([exe,"--protocol","usi"],text=True,stdin=subprocess.PIPE,
                              stdout=subprocess.PIPE) as p:
            try:
                api["setup"](p,net,99999,4)
                checked=outcomes(api,solve,p,position,selected,actor,1000000)
                print(json.dumps(dict(reply=move,step="all",choice=selected,**checked)),flush=True)
                if move=="10k10h":
                    replies=checked["defenses"]
                    rest=[m for m,r in replies.items() if r["status"]!="mate"]
                    assert selected=="9h10h11h" and rest==["5k5c+"]
                    alt=position+[selected,rest[0]]
                    next_move=first["depths"][-1][4].split()[2]
                    assert next_move=="4c5c"
                    follow=outcomes(api,solve,p,alt,next_move,actor,1000000)
                    print(json.dumps(dict(reply=rest[0],step="follow",choice=next_move,**follow)),flush=True)
            finally:
                if p.poll() is None:
                    api["send"](p,"quit")
                if p.wait(timeout=20):
                    raise RuntimeError(p.returncode)


if __name__=="__main__":
    main(*map(Path,sys.argv[1:]))
