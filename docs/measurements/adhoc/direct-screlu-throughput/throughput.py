"""Compare throughput on the same core, balancing each build's place in a round."""
import json
from pathlib import Path
import re
import runpy
import sys

# The path is relative to the worktree that holds these frozen measurements.
compat = Path(__file__).resolve().parents[2] / "direct-screlu-evaluation" / "direct-screlu-evaluation-compatibility" / "compat.py"
source = runpy.run_path(str(compat))
engine, weights = map(Path, sys.argv[1:])
configs = [
    ("before", source["OLD"], source["GEN3"]),
    ("after", engine, source["GEN3"]),
    ("corrected", engine, weights/source["LEGACY"]["corrected"][2]),
    ("v260", engine, weights/source["LEGACY"]["v260"][2]),
]
reference = {}
# In each four-round block, every condition immediately follows every other one once.
for block in range(2):
    for r in range(4):
        order = [(r+i)%4 for i in (0,1,3,2)]
        for i in order[::1 if block == 0 else -1]:
            label, exe, net = configs[i]
            out = source["run"](exe, net, "lishogi", "bench depth 15", 256)
            rows = [s.partition(" elapsed=")[0] for s in out if s.startswith("info string position=")]
            if len(rows)!=15 or reference.setdefault(net,rows)!=rows:
                raise ValueError((label,rows))
            summary, = [s for s in out if s.startswith("info string summary:")]
            m = re.fullmatch(r"info string summary: positions=15 depth=15 nodes=(\d+) elapsed=([\d.]+)s nps=(\d+)",summary)
            if not m:
                raise ValueError(summary)
            print(json.dumps(dict(label=label, trial=4*block+r, nodes=int(m[1]), elapsed=float(m[2]), nps=int(m[3]))),flush=True)
