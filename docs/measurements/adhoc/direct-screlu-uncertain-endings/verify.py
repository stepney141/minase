"""Check only the unresolved positions using the mate solver of the engine that played."""
from hashlib import sha256
from pathlib import Path
import json
import runpy
import subprocess
import sys


def jobs(file):
    seen=set()
    for line in file.read_bytes().splitlines():
        row=json.loads(line)
        name,i,j=row["run"],row["pair"],row["game"]
        root=Path("data/matches",name)
        match=json.loads((root/"manifest.json").read_bytes())
        games=json.loads((root/"pairs"/f"{i:020}.json").read_bytes())
        game=games["games"][j-1]
        assert game["termination"]==row["result"]
        assert game["candidate_color"]==row["candidate"]
        for hand,reason in row["open"]:
            k=name,i,j,hand
            assert k not in seen
            seen.add(k)
            turn=game["turns"][hand-1]
            side=turn["side"]
            assert side!=row["result"].get("winner")
            role="candidate" if side==row["candidate"] else "baseline"
            prior=games["opening"]["moves"]+[r["response"]["usi"] for r in game["turns"][:hand-1]]
            assert side==("black" if len(prior)%2==0 else "white")
            yield dict(run=name,pair=i,game=j,hand=hand,side=side,role=role,
                       move=turn["response"]["usi"],prior=reason),match[role],prior


def recheck(p,api,history,limit):
    api["send"](p,"usinewgame","position startpos moves "+" ".join(history),
                "state",f"go mate infinite nodes {limit}")
    lines=api["read"](p,"checkmate ")
    assert lines[0].startswith("state rules L1,L2,P0,P3,R1,E1,E3 board ") and lines[0].endswith(" status ongoing")
    stats,=[s for s in lines if s.startswith("info string mate-stats ")]
    fields=dict(entry.split("=") for entry in stats.split()[3:])
    state=fields["verified"]
    assert state in ("mate","nomate","unknown")
    assert (state!="unknown")==(fields["verification"]=="passed")
    assert int(fields["visits"])<=limit
    if state=="nomate":
        assert lines[-1]=="checkmate nomate"
    if state=="mate":
        assert len(lines[-1].split())>=2
    return dict(stats=fields,answer=lines[-1])


def main(src,file,net,mb,limit):
    api=runpy.run_path(str(src/"replay.py"))
    targets=list(jobs(file))
    for role in ("candidate","baseline"):
        subset=[entry for entry in targets if entry[0]["role"]==role]
        if not subset:
            continue
        spec=subset[0][1]
        assert all(m==spec for _,m,_ in subset)
        assert sha256(net.read_bytes()).hexdigest()==net.stem==spec["network_sha256"]
        identity=spec["identity"]
        assert identity["kind"]=="commit"
        engine=Path("target/match-cache",identity["hash"],"minase")
        assert sha256(engine.read_bytes()).hexdigest()==identity["sha256"]
        with subprocess.Popen([engine,"--protocol","usi"],text=True,stdin=subprocess.PIPE,
                              stdout=subprocess.PIPE) as p:
            try:
                api["setup"](p,net,99999,mb)
                api["send"](p,"setoption name MateGoal value any","isready")
                api["read"](p,"readyok")
                for key,_,history in sorted(subset,key=lambda x:x[0]["prior"]):
                    proof=recheck(p,api,history,limit)
                    print(json.dumps(dict(**key,**proof,hash_mb=mb,budget=limit)),flush=True)
            finally:
                if p.poll() is None:
                    api["send"](p,"quit")
                if p.wait(timeout=20):
                    raise RuntimeError(p.returncode)


if __name__=="__main__":
    main(*map(Path,sys.argv[1:4]),*map(int,sys.argv[4:]))
