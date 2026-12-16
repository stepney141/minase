"""Separate transposition-table reuse from history-table reuse on one recorded turn."""
from pathlib import Path
import json
import runpy
import subprocess
import sys


def compare(earlier,run,i,j,h,length):
    src=Path(__file__).parent
    api=runpy.run_path(str(earlier/"replay.py"))
    root=Path("data/matches",run)
    engine,net=runpy.run_path(str(src/"confirm.py"))["setup_run"](root,"candidate")
    jobs,now=runpy.run_path(str(src/"warm.py"))["histories"](root,i,j,h)
    assert 0<length<=len(jobs)
    send=api["send"]
    for key,commands in (
        ("both",[]),
        ("tt",["setoption name Threads value 2","setoption name Threads value 1"]),
        ("empty",["usinewgame"]),
    ):
        with subprocess.Popen([engine,"--protocol","usi"],stdin=subprocess.PIPE,
                              stdout=subprocess.PIPE,text=True) as p:
            try:
                api["setup"](p,net,99999)
                for prev,limit in jobs[-length:]:
                    log=api["query"](p,prev,limit)
                    assert log["depths"][-1][0]==int(limit.split()[1])
                send(p,*commands,"isready")
                api["read"](p,"readyok")
                out=api["query"](p,*now)
                print(json.dumps(dict(keep=key,n=length,**out)),flush=True)
            finally:
                if p.poll() is None:
                    send(p,"quit")
                if p.wait(timeout=20):
                    raise ValueError(p.returncode)


if __name__=="__main__":
    compare(Path(sys.argv[1]),sys.argv[2],*map(int,sys.argv[3:]))
