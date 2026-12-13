import json
import re
import runpy
import sys
import statistics
import subprocess
from itertools import islice

audit = runpy.run_path("docs/audits/gen3-network-against-v2-6-0-2026-12-06/analyze.py")
run = "diag-v310-vs-v260-haitaka-rules-stc"
rules = audit["STC_RUNS"][run]
positions = [moves[:i] for (_, moves, _, _, _) in islice(audit["load"](run), 0, 12, 2) for i in [70, 200]]
assert len(positions) == 12
for args in sys.argv[1:]:
    executable, net = args.split(",")
    cmd = [executable, "--protocol", "usi"]
    if net == "embedded":
        cmd += ["--rules", rules]
        opts = ""
    else:
        opts = f"setoption name RuleSet value {rules}\nsetoption name EvalFile value {net}\n"
    rows = []
    for moves in positions:
        script = "usi\n" + opts + "isready\n" + audit["position_command"](moves) + "go nodes 400000\n"
        result = subprocess.run(cmd, input=script, text=True, capture_output=True, check=True)
        if result.stderr or "error" in result.stdout.lower() or "bestmove " not in result.stdout:
            raise RuntimeError((cmd, result.stderr, result.stdout[-800:]))
        last = [line for line in result.stdout.splitlines() if line.startswith("info") and " nps " in line][-1]
        rows.append([int(re.search(rf" {key} (\d+)", last).group(1)) for key in ["depth","nodes","time"]])
    print(json.dumps(dict(engine=executable, network=net, depths=[r[0] for r in rows], mean_depth=statistics.mean(r[0] for r in rows), nodes=sum(r[1] for r in rows), time_ms=sum(r[2] for r in rows))),flush=True)
