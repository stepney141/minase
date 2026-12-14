"""Check the actual final move against the full history of each recorded game."""
from hashlib import sha256
import json
from pathlib import Path
import subprocess
import sys


def main(path, engine, net):
    assert sha256(net.read_bytes()).hexdigest()==net.stem
    requests=["usi","setoption name USI_Hash value 1","setoption name RuleSet value lishogi",
              f"setoption name EvalFile value {net}", "isready"]
    expected=[]
    for r in map(json.loads,path.read_text().splitlines()):
        if r["stage"]!=1:
            continue
        requests.extend(["usinewgame", "position startpos moves "+r["moves"]+" "+r["move"], "state"])
        reason={"royalsLost":"royal-capture","bareKing":"bare-king"}[r["status"]]
        expected.append("win "+("black","white")[r["winner"]]+" "+reason)
    requests.append("quit")
    result=subprocess.run([engine,"--protocol","usi"],input="\n".join(requests)+"\n",
                          text=True,capture_output=True,check=True)
    assert not result.stderr and "error" not in result.stdout.lower()
    statuses=[s.split(" status ")[1] for s in result.stdout.splitlines()
              if s.startswith("state rules L1,L2,P0,P3,R1,E1,E3 board ")]
    assert len(statuses)==len(expected)==1552
    assert statuses==expected
    print("matched",len(statuses))


if __name__=="__main__":
    main(*map(Path,sys.argv[1:]))
