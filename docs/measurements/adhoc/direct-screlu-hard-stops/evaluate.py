"""Compare the played move and both recommendations on the resulting positions."""
import json
from pathlib import Path
import runpy
import sys


def evaluate(src,exe,net,run,source,control,first,stop,cap):
    api=runpy.run_path(str(src/"replay.py"))
    samples=[json.loads(line) for line in source.read_bytes().splitlines()]
    short=[json.loads(line) for line in control.read_bytes().splitlines()]
    positions=list(api["positions"](run,151,"candidate"))
    assert len(positions)==len(samples)==len(short)==329 and 0<=first<stop<=len(samples)
    for idx in range(first,stop):
        point=samples[idx]
        key,history=positions[idx]
        moves=[key["move"]]
        for trial,multiple in ((point,4),(short[idx],1)):
            assert trial["idx"]==idx and all(trial[k]==v for k,v in key.items())
            assert trial["ms"]==(multiple*key["elapsed"]+999999)//1000000
            moves.extend(trial["trial"][k] for k in ("best","stable"))
        moves=list(dict.fromkeys(moves))
        results={}
        if len(moves)>1:
            for move in moves:
                child=api["query"](exe,net,history+[move],f"nodes {cap}")
                if "end" not in child:
                    assert child["stop"] in ("nodes","depth") and not child["partial"]
                    assert 0<=child["nodes"]<=cap
                results[move]=child
        print(json.dumps(dict(idx=idx,cap=cap,results=results)),flush=True)


if __name__=="__main__":
    evaluate(*map(Path,sys.argv[1:4]),sys.argv[4],*map(Path,sys.argv[5:7]),*map(int,sys.argv[7:]))
