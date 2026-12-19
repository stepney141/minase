"""Compare search parameters on the same 12 positions, preserving all time management options."""
import json
from itertools import islice
from pathlib import Path
import re
import runpy
import subprocess
import sys

V260 = "bac8e2c9367107d47d8cb3c71ae6757044d0ddc8"
MASTER = "f4f03a344d6811dc07ab7960f8bb1f944767b31b"
audit = runpy.run_path("docs/audits/gen3-network-against-v2-6-0-2026-12-06/analyze.py")
run = "diag-v310-vs-v260-haitaka-rules-stc"
rules = audit["STC_RUNS"][run]


def params(commit, subdir):
    spec = f"{commit}:crates/minase/src/search/{subdir}params.rs"
    text = subprocess.check_output(["git", "show", spec], text=True)
    result = {}
    for name, value, lo, hi in re.findall(r"^    (\w+)\(\w+\): ([\d_-]+), ([\d_-]+), ([\d_-]+);$", text, re.M):
        if name in result:
            raise ValueError(name)
        result[name] = tuple(map(int, (value, lo, hi)))
    if len(result) != 104:
        raise ValueError(spec)
    return result


old = params(V260, "alphabeta/")
current = params(MASTER, "")
if old.keys() != current.keys():
    raise ValueError("coefficient list changed")
if any(v[1:] != current[k][1:] for k,v in old.items()):
    raise ValueError("coefficient bounds changed")
overrides = {k:v[0] for k,v in old.items() if v != current[k]}
if len(overrides) != 100:
    raise ValueError(len(overrides))


search_keys = list(current)[:list(current).index("ExpectedPlies")]
if len(search_keys) != 85 or search_keys[-1] != "QsearchMoveLimit":
    raise ValueError("search parameter boundary")
overrides = {k:v for k,v in overrides.items() if k in search_keys}
if len(overrides) != 83:
    raise ValueError(len(overrides))


def search(executable, net, moves, legacy, limit):
    script = ["usi", f"setoption name RuleSet value {rules}", f"setoption name EvalFile value {net}"]
    if legacy:
        script.extend(f"setoption name Tune_{k} value {v}" for k,v in overrides.items())
    script.extend(["isready", audit["position_command"](moves).strip(), "go " + limit, ""])
    p = subprocess.run([executable, "--protocol", "usi"], input="\n".join(script),
                       check=True, text=True, capture_output=True)
    output = p.stdout.splitlines()
    declared = {k:tuple(map(int, (v,lo,hi))) for k,v,lo,hi in re.findall(
        r"^option name Tune_(\w+) type spin default (-?\d+) min (-?\d+) max (-?\d+)$", p.stdout, re.M)}
    if declared != current:
        raise ValueError((len(declared), next(((k, v, declared.get(k)) for k,v in current.items()
                                                 if k not in declared or declared[k] != v), None)))
    if (p.stderr or "error" in p.stdout.lower() or "readyok" not in output
            or f"info string network_sha256 {Path(net).stem}" not in output):
        raise ValueError((p.stderr, [s for s in output if "error" in s.lower()][:2]))
    best, = [s.split()[1] for s in output if s.startswith("bestmove ")]
    last = [s for s in output if s.startswith("info") and " nps " in s][-1]
    result = {key:int(re.search(rf" {key} (\d+)", last).group(1)) for key in ["depth", "nodes"]}
    result["best"] = best
    result["score"] = re.search(r" score (\w+ [+-]?\d+)", last)[1]
    return result


if __name__ == "__main__":
    exe = sys.argv[1]
    cases = [m[:i] for _,m,*_ in islice(audit["load"](run), 0, 12, 2) for i in (70,200)]
    if len(cases) != 12:
        raise ValueError(len(cases))
    limits = ("nodes 400000", "btime 10000 wtime 10000 binc 100 winc 100",
              "btime 60000 wtime 60000 binc 200 winc 200")
    for net in sys.argv[2:]:
        for limit in limits:
            paired = []
            for i, case in enumerate(cases):
                row = {}
                for legacy in (bool(i%2), not bool(i%2)):
                    row["legacy" if legacy else "current"] = search(exe, net, case, legacy, limit)
                paired.append(row)
            print(json.dumps(dict(net=net, limit=limit, rows=paired)), flush=True)
