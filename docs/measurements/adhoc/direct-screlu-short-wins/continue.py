"""Replay every alternative that allows the defending side to survive six plies."""
import json
from pathlib import Path
import runpy
import sys


def query(usi, p, line):
    print("position startpos moves " + " ".join(line), "state", sep="\n", file=p.stdin, flush=True)
    state, = usi["read_until"](p,"state ")
    assert state.startswith("state rules L1,L2,P0,P3,R1,E1,E3 ")
    return state.split(" status ")[1]


def choose(usi, p, nodes):
    print("moves", f"go nodes {nodes}", sep="\n", file=p.stdin, flush=True)
    rows = usi["read_until"](p, "bestmove ")
    best = usi["only"](rows, "bestmove ").split()[0]
    assert best in usi["only"](rows, "moves ").split()
    step = [line for line in rows if line.startswith("info depth ")]
    info = step[-1].split()
    assert best == info[info.index("pv")+1]
    assert 0 < int(info[info.index("nodes")+1]) <= nodes
    assert usi["only"](rows, "info string stop ") in ("nodes","depth")
    return [best, int(info[2]), info[4], info[5]]


def play(usi, engine, nets, history, move, nodes):
    assert len(history)+1 < 4096
    trace = []
    with usi["start"](engine,nets["black"]) as b, usi["start"](engine,nets["white"]) as w:
        players=(b,w)
        p = players[len(history)%2]
        print("usinewgame", file=b.stdin)
        print("usinewgame", file=w.stdin)
        assert query(usi,p,history)=="ongoing"
        cold = choose(usi,p,nodes)
        print("usinewgame", file=p.stdin)
        history.append(move)
        while True:
            p = players[len(history)%2]
            state = query(usi,p,history)
            if state!="ongoing" or len(history)==4096:
                assert state==query(usi,players[1-len(history)%2],history)
                break
            row = choose(usi,p,nodes)
            trace.append(row)
            history.append(row[0])
    return cold, state, trace


def run(usi, engine, nets, case, move, nodes):
    name,k,j = case["run"],case["pair"],case["game"]
    pair = json.loads((Path("data/matches",name,"pairs")/f"{k:020}.json").read_text())
    game = pair["games"][j-1]
    side = game["termination"]["winner"]
    i = case["hand"]-1
    assert game["turns"][i]["side"] != side
    history = pair["opening"]["moves"]+[r["response"]["usi"] for r in game["turns"][:i]]
    assert move in case["avoid_six"]
    cold, state, trace = play(usi, engine, nets, history, move, nodes)
    return dict(run=name,pair=k,game=j,hand=i+1,winner=side,nodes=nodes,actual=game["turns"][i]["response"]["usi"],
                cold=cold,alternative=move,status=state,plies=len(trace),trace=trace)


if __name__=="__main__":
    driver,engine,net,proof = map(Path,sys.argv[1:])
    usi=runpy.run_path(str(driver))
    nets = {"black": net, "white": net}
    for case in map(json.loads,proof.read_text().splitlines()):
        for move in case["avoid_six"]:
            for limit in (20000,80000):
                row=run(usi,engine,nets,case,move,limit)
                print(json.dumps(row,separators=(",",":")),flush=True)
