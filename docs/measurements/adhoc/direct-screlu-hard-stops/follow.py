"""Repeat the two continuations of pair 56 with progressively larger limits."""
from hashlib import sha256
import json
from pathlib import Path
import runpy
import sys


def main(src, run, net):
    usi=runpy.run_path(str(src.parent/"direct-screlu-human-games/measure.py"))
    parser=runpy.run_path(str(src.parent/"direct-screlu-short-wins/continue.py"))
    replay=runpy.run_path(str(src/"replay.py"))
    follow=runpy.run_path(str(src/"trace.py"))["continue_game"]
    match=Path("data/matches",run)
    manifest=json.loads((match/"manifest.json").read_bytes())
    engines=[]
    for role in ("candidate","baseline"):
        data=manifest[role]
        binary=data["identity"]
        path=Path("target/match-cache",binary["hash"],"minase")
        assert sha256(path.read_bytes()).hexdigest()==binary["sha256"]
        assert sha256(net.read_bytes()).hexdigest()==data["network_sha256"]==net.stem
        engines.append(path)
    key,history=list(replay["positions"](run,151,"candidate"))[93]
    assert (key["pair"],key["game"],key["turn"],key["side"],key["move"])==(56,1,303,"black","3k8f")
    assert len(history)%2==0
    for cap in (20000,80000,320000,1280000):
        for move in (key["move"],"10f12d"):
            result=follow(usi,parser,engines,net,history,move,cap)
            assert result["status"]!="ongoing" or len(history)+1+len(result["trace"])==4096
            print(json.dumps(dict(tree=cap,choice=move,**result)),flush=True)


if __name__=="__main__":
    main(Path(sys.argv[1]),sys.argv[2],Path(sys.argv[3]))
