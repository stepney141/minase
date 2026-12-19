"""Search the recorded and predicted replies again with a new process at each root."""
from hashlib import sha256
import json
from pathlib import Path
import re
import subprocess
import sys


def read(p, end):
    result=[]
    while True:
        line=p.stdout.readline().strip()
        if not line or "error" in line.lower():
            raise ValueError((end,line,result[-3:]))
        result.append(line)
        if line.startswith(end):
            return result


def send(p,*lines):
    print(*lines,sep="\n",file=p.stdin,flush=True)


def setup(p, net, resign, size=256):
    assert sha256(net.read_bytes()).hexdigest()==net.stem
    send(p,"usi","setoption name RuleSet value lishogi","setoption name Threads value 1",
         f"setoption name USI_Hash value {size}",f"setoption name EvalFile value {net}",
         f"setoption name ResignValue value {resign}","isready")
    start=read(p,"readyok")
    assert f"info string network_sha256 {net.stem}" in start
    assert "option name ResignValue type spin default 20000 min 1 max 99999" in start
    send(p,"usinewgame")


def query(p,moves,limit):
    send(p,"position startpos moves "+" ".join(moves),"state","moves","go "+limit)
    state,legal,*lines=read(p,"bestmove ")
    assert state.endswith(" status ongoing") and legal.startswith("moves ")
    data=[]
    for row in lines:
        if not row.startswith("info depth "):
            continue
        hit=re.fullmatch(r"info depth (\d+) score (cp|mate) ([+-]?\d+) nodes (\d+) "
                         r"nps \d+ time \d+ pv (.*)",row)
        if not hit:
            raise ValueError(row)
        d,unit,s,n,pv=hit.groups()
        assert int(d)==1+len(data)
        data.append([int(d),unit,s,int(n),pv])
    best=lines[-1].split()[1]
    assert data[-1][-1].split()[0] in legal.split()
    if best!="resign":
        assert best==data[-1][-1].split()[0]
    return dict(state=state,best=best,depths=data)


def search(engine,net,commands,resign):
    with subprocess.Popen([engine,"--protocol","usi"],stdin=subprocess.PIPE,stdout=subprocess.PIPE,
                          text=True) as p:
        try:
            setup(p,net,resign)
            return [query(p,m,l) for m,l in commands]
        finally:
            if p.poll() is None:
                send(p,"quit")
            if p.wait(timeout=20):
                raise ValueError(p.returncode)


def positions(saved):
    pair=json.loads(saved.read_text())
    assert pair["pair_number"]==195
    game=pair["games"][0]
    turns=game["turns"]
    assert game["termination"]["winner"]=="black" and turns[310]["side"]=="black"
    before=pair["opening"]["moves"]+[h["response"]["usi"] for h in turns[:310]]
    reply=before+[turns[310]["response"]["usi"]]
    return [before,reply,reply+[turns[310]["ponder"]],reply+[turns[311]["response"]["usi"]]]


def check_defenses(p, before):
    send(p, "position startpos moves "+" ".join(before), "state", "moves")
    state,reply=read(p,"moves ")
    assert state.endswith(" b status ongoing")
    moves=reply.split()[1:]
    assert len(set(moves))==len(moves)>0
    for m in moves:
        send(p, "usinewgame", "position startpos moves "+" ".join(before+[m]), "state")
        current,=read(p,"state ")
        assert current.endswith(" w status ongoing")
        send(p,"go mate infinite nodes 1000000")
        result=read(p,"checkmate ")
        stats=dict(entry.split("=") for entry in result[-2].split()[3:])
        assert stats["verified"]=="mate" and stats["verification"]=="passed"
        yield dict(move=m,verified=stats["verified"],verification=stats["verification"],
                   reason=stats["reason"],visits=int(stats["visits"]),answer=result[-1])


def shortest(p, reply):
    send(p,"setoption name MateGoal value shortest","isready")
    read(p,"readyok")
    send(p,"usinewgame","position startpos moves "+" ".join(reply),"state","go mate infinite nodes 1000000")
    result=read(p,"checkmate ")
    assert result[0].endswith(" w status ongoing")
    assert result[-2].startswith("info string mate-shortest status=exact ")
    pv=result[-1].split()[1:]
    send(p,"usinewgame","position startpos moves "+" ".join(reply+pv),"state")
    final,=read(p,"state ")
    assert " status win white " in final
    return [result[-2],result[-1],final]


def main(record, engine, gen3, corrected):
    before,reply,predicted,played=positions(record)
    roots=[]
    for net in (gen3,corrected):
        for i,position in enumerate((before,reply,predicted,played)):
            result,=search(engine,net,[(position,"nodes 2000000")],99999)
            roots.append(dict(index=i,net=net.stem,**result))
        resign,=search(engine,net,[(before,"nodes 2000000")],20000)
        assert resign["best"]=="resign" and resign["depths"]==roots[-4]["depths"]
    with subprocess.Popen([engine,"--protocol","usi"],stdin=subprocess.PIPE,
                          stdout=subprocess.PIPE,text=True) as p:
        try:
            setup(p,gen3,99999,4)
            defenses=list(check_defenses(p,before))
            send(p,"setoption name USI_Hash value 256","isready")
            read(p,"readyok")
            line=shortest(p,reply)
        finally:
            if p.poll() is None:
                send(p,"quit")
            if p.wait(timeout=20):
                raise ValueError(p.returncode)
    print(json.dumps(dict(roots=roots,defenses=defenses,shortest=line),indent=2))


if __name__=="__main__":
    main(*map(Path,sys.argv[1:]))
