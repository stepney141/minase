"""Replay identical hands from both games, alternating builds inside a pair."""
from hashlib import sha256
import json
import os
from pathlib import Path
import runpy
import sys
from tempfile import TemporaryDirectory

script, folder, pair_run, mode, *weights = sys.argv[1:]
driver = runpy.run_path(script)
base = Path(folder)
networks = list(map(Path, weights))
policy = json.loads((base / "policy.json").read_text())
if ([p.stem for p in networks] != policy["networks"] or len(networks) != 2
        or any(sha256(p.read_bytes()).hexdigest() != p.stem for p in networks)):
    raise ValueError("network identity")
if Path(pair_run).name != policy["input"]:
    raise ValueError(pair_run)
cases = list(driver["recorded"](pair_run, networks[0]))
if len(cases) != 2 or any(len(side) != 150 for side in cases):
    raise ValueError("expected two replays of 150 turns")
if mode == "check":
    cpu, rounds, events = 19, 1, ("instructions", "branch-misses")
elif mode == "measure":
    cpu, rounds, events = 3, 10, ("cycles", "instructions", "br_misp_retired.cond")
else:
    raise ValueError(mode)
if os.sched_getaffinity(0) != {cpu} or driver["EVENTS"] != events:
    raise ValueError("wrong CPU or counters")
with TemporaryDirectory() as tmp:
    digest = {}
    for r in range(rounds):
        for j, net in enumerate(networks):
            for k, (case, games) in enumerate((("bench", []), ("replay", cases))):
                builds = ("reference", "packed")
                if (r + j + k) % 2:
                    builds = builds[::-1]
                for version in builds:
                    result = driver["workload"](base / version, net, games, Path(tmp) / "counts")
                    key = net.stem, case
                    if result["digest"] != digest.setdefault(key, result["digest"]):
                        raise ValueError((key, version, result["digest"], digest[key]))
                    if mode == "check" and case == "bench":
                        del result["counts"]["search_seconds"]
                    print(json.dumps(dict(round=r + 1, net=net.stem, variant=version,
                                          task=case, **result)), flush=True)
