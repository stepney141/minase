"""Re-use all the positions and move choices from the first study."""

import json
import shutil
import sys
from hashlib import sha256
from pathlib import Path

source, target = map(Path, sys.argv[1:])
spec = json.loads((target / "retest.json").read_bytes())
for f, key in (("design.json", "source_sha256"), ("selected.json", "sample_sha256")):
    assert sha256((source / f).read_bytes()).hexdigest() == spec[key]
cfg = json.loads((source / "design.json").read_bytes())
assert cfg["nodes"] == 20000 and spec["replay_nodes"] == 80000
cfg["nodes"] = spec["replay_nodes"]
cfg["play"] = spec["repeat"]
assert sha256((source / "positions.jsonl").read_bytes()).hexdigest() == cfg["digest"]
with (target / "design.json").open("x") as out:
    json.dump(cfg, out, indent=2)
for name in ("positions.jsonl", "selected.json", "roots.py", "continue.py", "report.py"):
    with (target / name).open("xb") as out, (source / name).open("rb") as original:
        shutil.copyfileobj(original, out)
