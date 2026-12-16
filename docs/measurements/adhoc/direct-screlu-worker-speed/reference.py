"""Check the rule set at each depth against the tournament binaries."""
from hashlib import sha256
from pathlib import Path
import json
import re
import runpy
import sys


def main(verification,source,left,trial,net,right,other,gen3,depth):
    api=runpy.run_path(str(verification))
    listing=source.read_text().split("const BENCH_POSITIONS:")[1].split("];")[0]
    positions=dict(re.findall(r'name: "([^"]+)",\s+sfen: "([^"]+)",',listing))
    assert len(positions)==15
    for normal,modified,weight in ((left,trial,net),(right,other,gen3)):
        assert sha256(weight.read_bytes()).hexdigest()==weight.stem
        fixed,_=api["bench"](modified,weight,"lishogi",depth,1)
        api["verify"](normal,weight,"lishogi",depth,fixed,positions)
        print(json.dumps(dict(network=weight.stem,depth=depth,lishogi=fixed)),flush=True)


if __name__=="__main__":
    main(*map(Path,sys.argv[1:9]),int(sys.argv[9]))
