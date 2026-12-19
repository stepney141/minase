"""Count available wins in the deliberately selected set again at 80,000 nodes."""
import json
import sys
from pathlib import Path

d=Path(sys.argv[1])
def load(name):
    return [json.loads(line) for line in (d/name).open()]

subset=load("picks.jsonl")
classes={(t["game"],t["stage"]):t for t in load("classified.jsonl")}
assert len(subset)==18
for actor in ("gen3","direct","trial","before"):
    retained=changed=missed=lost=0
    for x,y in zip(subset,load(actor+"-deep.jsonl"),strict=True):
        k=x["game"],x["stage"]
        assert k==(y["game"],y["stage"])
        t=classes[k]
        assert t["one"] or t["three"]
        prev=[m for m,by in x["choices"].items() if actor in by]
        found=y["best"] in t["one"]+t["three"]
        lost+=y["best"] in t["lost"]
        missed+=bool(prev)
        changed+=bool(prev) and found
        retained+=not prev and found
    print(actor,missed,changed,retained,lost)
