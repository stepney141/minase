"""Independently check every distinct root decision, allowing any legal response."""
from collections import defaultdict
import json
from pathlib import Path
import runpy
import subprocess
import sys


def trials(paths):
    selected=defaultdict(set)
    for path in paths:
        for line in path.read_bytes().splitlines():
            row=json.loads(line)
            i=row["index"]
            selected[i].add(row["decision"]["best"])
    return selected


def main(src,exe,net,lo,hi,paths):
    study=runpy.run_path(str(Path(__file__).with_name("measure.py")))
    api=runpy.run_path(str(src/"direct-screlu-resignation/replay.py"))
    mate=src/"direct-screlu-checking-wins"
    solve=runpy.run_path(str(mate/"verify.py"))["solve"]
    outcomes=runpy.run_path(str(mate/"choices.py"))["outcomes"]
    positions=list(study["positions"]())
    options=trials(paths)
    assert 1<=lo<=hi<=len(positions)
    for i in range(lo,hi+1):
        key,moves=positions[i-1]
        actor="white" if len(moves)%2 else "black"
        with subprocess.Popen([exe,"--protocol","usi"],text=True,stdin=subprocess.PIPE,
                              stdout=subprocess.PIPE) as p:
            try:
                api["setup"](p,net,99999,4)
                root=solve(p,api,moves,"any",1000000)
                assert root["status"]=="mate"
                assert options[i]
                for mv in sorted(options[i]):
                    verdict=outcomes(api,solve,p,moves,mv,actor,1000000)
                    print(json.dumps(dict(index=i,key=key,move=mv,root=root,**verdict),
                                     separators=(",",":")),flush=True)
            finally:
                if p.poll() is None:
                    api["send"](p,"quit")
                if p.wait(timeout=20):
                    raise RuntimeError(p.returncode)


if __name__=="__main__":
    main(*map(Path,sys.argv[1:4]),*map(int,sys.argv[4:6]),list(map(Path,sys.argv[6:])))
