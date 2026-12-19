"""Compare the number of positions searched before recognizing a forcing move."""
from pathlib import Path
import json
import runpy
import sys


def inspect(driver, engine, net, case, j, h, limit):
    query = runpy.run_path(str(driver))["search"]
    pair = json.loads(case.read_bytes())
    turns = pair["games"][j-1]["turns"]
    position = pair["opening"]["moves"] + [t["response"]["usi"] for t in turns[:h-1]]
    result, = query(engine, net, [(position, f"nodes {limit}")], 99999)
    assert result["depths"][-1][3] <= limit
    print(json.dumps(result, separators=(",", ":")))


if __name__ == "__main__":
    inspect(*map(Path, sys.argv[1:5]), *map(int, sys.argv[5:]))
