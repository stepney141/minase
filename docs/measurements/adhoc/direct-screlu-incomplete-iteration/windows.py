"""Change the three window coefficients at the previously verified loss."""
from hashlib import sha256
import json
from pathlib import Path
import runpy
import sys


def check(src, d, exe, net, ref):
    params = runpy.run_path(str(src.parent/"direct-screlu-search-activation/activation.py"))
    search = runpy.run_path(str(src.parent/"direct-screlu-recorded-clocks/at_clock.py"))["search"]
    history = runpy.run_path(str(src/"observe.py"))["history"]()
    position = dict(position=" ".join(history+["4d3c"]), clock="nodes 32000000")
    keys = ("AspirationDelta","AspirationScoreWidth","AspirationGrowth")
    updated = params["overrides"]
    assert len(updated)==83 and [updated[k] for k in keys]==[95,5,156]
    assert [params["current"][k][0] for k in keys]==[49,12,185]
    assert sha256(exe.read_bytes()).hexdigest()=="6ab70613af14b19616b0e7e33afb71d9fc096f1b0a2898dc9e7bcf16cdd2c7e7"
    tests = [(None,{})]
    for mask in range(8):
        test = {k:v for k,v in updated.items()
                if k not in keys or mask&(1<<keys.index(k))}
        assert len(test)==80+mask.bit_count()
        tests.append((mask,test))
    reference = [json.loads(line) for line in ref.read_bytes().splitlines()]
    with (d/"sensitivity.jsonl").open("x") as records:
        for mask, options in tests:
            result = search(exe,net,position,bool(options),dict(current=params["current"],overrides=options))
            assert result["stop"]=="nodes"
            rows = []
            for line in result["pv"]:
                fields=line.split()
                assert [fields[j] for j in (0,1,3,6,8)]==["info","depth","score","nodes","pv"]
                rows.append([int(fields[2]),fields[4],fields[5],int(fields[7])," ".join(fields[9:])])
            if mask is None or mask==7:
                key = "c4dda0b3" if mask is None else "92755751"
                hit, = [r for r in reference if key in r["engine"] and r.get("nodes")==32000000
                         and r["extra"]==["4d3c"]]
                assert result["best"]==hit["best"] and rows==hit["depths"]
            exact = [r[0] for r in rows if r[1:3]==["mate","-4"] and r[4].split()[0]=="6a5b"]
            print(mask, result["best"], rows[-1][:4], exact, flush=True)
            print(json.dumps(dict(mask=mask,moves=rows,first=exact[:1])),file=records,flush=True)


if __name__=="__main__":
    check(*map(Path,sys.argv[1:]))
