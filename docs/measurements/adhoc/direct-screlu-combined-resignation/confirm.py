"""Check the recorded loss prediction and each legal defense in a game that reversed."""
from hashlib import sha256
import json
from pathlib import Path
import runpy
import subprocess
import sys


def positions(root,n,j,k):
    pair=json.loads((root/"pairs"/f"{n:020}.json").read_bytes())
    game=pair["games"][j-1]
    moves=game["turns"]
    before=pair["opening"]["moves"]+[t["response"]["usi"] for t in moves[:k-1]]
    side=moves[k-1]["side"]
    assert game["termination"]["winner"]==side
    assert moves[k-1]["evaluation"]["score"]["kind"]=="mated_in"
    assert moves[k-1]["evaluation"]["bound"]=="exact"
    a=moves[k-1]["response"]["usi"]
    b=moves[k-1]["ponder"]
    c=moves[k]["response"]["usi"]
    assert b and b!=c
    return before,a,b,c


def setup_run(folder,role):
    match=json.loads((folder/"manifest.json").read_text())
    assert match["rules_source"]=="lishogi"
    spec=match[role]
    exe=Path("target/match-cache",spec["identity"]["hash"],"minase")
    net=Path(spec["options"][0][1])
    assert sha256(exe.read_bytes()).hexdigest()==spec["identity"]["sha256"]
    assert sha256(net.read_bytes()).hexdigest()==spec["network_sha256"]==net.stem
    return exe,net


def mate(p,h,cap):
    send(p,"usinewgame","position startpos moves "+" ".join(h),"state","moves",
         f"go mate infinite nodes {cap}")
    state,legal,*lines=read(p,"checkmate ")
    fields,=[l for l in lines if l.startswith("info string mate-stats ")]
    stats=dict(e.split("=") for e in fields.split()[3:])
    assert stats["verified"] in ("mate","nomate","unknown")
    assert (stats["verified"]=="unknown")!=(stats["verification"]=="passed")
    final=None
    if stats["verified"]=="mate":
        pv=lines[-1].split()[1:]
        send(p,"usinewgame","position startpos moves "+" ".join(h+pv),"state")
        final,=read(p,"state ")
        winner="black" if len(h)%2==0 else "white"
        assert " status win "+winner+" " in final
    return dict(state=state,moves=legal.split()[1:],lines=lines,final=final)


def check(engine,net,before,a,b,c):
    with subprocess.Popen([engine,"--protocol","usi"],stdin=subprocess.PIPE,
                          stdout=subprocess.PIPE,text=True) as p:
        try:
            setup(p,net,99999,256)
            send(p,"setoption name MateGoal value shortest","isready")
            read(p,"readyok")
            res=mate(p,before+[a],2000000)
            print(json.dumps(dict(step="reply",recorded=c,expected=b,**res)),flush=True)
            assert b in res["moves"] and c in res["moves"]
            send(p,"setoption name MateGoal value any","setoption name USI_Hash value 16","isready")
            read(p,"readyok")
            send(p,"usinewgame","position startpos moves "+" ".join(before),"state","moves")
            s,legal=read(p,"moves ")
            options=legal.split()[1:]
            assert len(set(options))==len(options)>0 and a in options
            print(json.dumps(dict(step="initial",state=s,moves=options)),flush=True)
            for move in options:
                d=mate(p,before+[move],1000000)
                print(json.dumps(dict(step="defense",move=move,lines=d["lines"],final=d["final"])),flush=True)
        finally:
            if p.poll() is None:
                send(p,"quit")
            if p.wait(timeout=20):
                raise RuntimeError(p.returncode)


if __name__=="__main__":
    src,run,n,j,k=sys.argv[1:]
    helpers=runpy.run_path(str(Path(src)/"replay.py"))
    send,read,setup=[helpers[t] for t in ("send","read","setup")]
    folder=Path("data/matches",run)
    before,a,b,c=positions(folder,int(n),int(j),int(k))
    check(*setup_run(folder,"candidate"),before,a,b,c)
