"""Count attempted promotions among all floor cuts in the original 16,000-node prefixes."""
from collections import Counter
import json
from pathlib import Path
import runpy
import sys

def inspect(diag, exe, gen3, corrected):
    q = runpy.run_path(diag)
    params = runpy.run_path(q["ROOT"] / "direct-screlu-search-activation/activation.py")
    tables = q["removal"]()
    modes = [("gen3", gen3, {}), ("direct", corrected, {}), ("trial", corrected, params["overrides"])]
    for mode, net, override in modes:
        counts = Counter()
        for index, (coords, moves) in enumerate(q["cases"]()):
            log, _ = q["search"](exe, Path(net), override, moves, 0)
            rows = q["populations"](log, tables[int(mode != "gen3")])["floor"]
            counts["all"] += len(rows)
            other = {(r["nodes"], r["key"], r["mv"]) for r in rows}
            for r in rows:
                if r["mv"].endswith("true }"):
                    counts["promote"] += 1
                    partner = (r["nodes"], r["key"], r["mv"].replace("true", "false"))
                    if partner in other:
                        counts["both"] += 1
        print(mode, json.dumps(counts), flush=True)

if __name__ == "__main__":
    inspect(*sys.argv[1:])
