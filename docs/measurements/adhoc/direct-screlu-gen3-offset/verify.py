"""Check offsets, match all original searches, and count best-move changes."""

import hashlib
import json
import statistics
import sys
from collections import Counter
from pathlib import Path


def analyze(plan, result, reference):
    a, b = result["before"], result["after"]
    assert len(a) == len(b) == len(reference) == 200
    assert plan["nodes"] == [20000, 80000]
    tallies = {}
    for j, limit in enumerate(plan["nodes"]):
        counts = [0, 0]
        changed = [0, 0]
        depths = []
        units = []
        for i, (x, y, r) in enumerate(zip(a, b, reference, strict=True), 1):
            n, moves, _, lengths, pv = r
            assert x["pair"] == y["pair"] == n == i
            side = len(moves) % 2
            assert x["side"] == y["side"] == side
            head = x[str(limit)]
            test = y[str(limit)]
            depth = lengths[j]
            assert depth == head[1]
            d, best, u, v, visits = pv[depth - 1]
            assert head == [best, d, u, v, visits]
            assert test[2] in ("cp", "mate") and 1 <= test[-1] <= limit and test[1] > 0
            counts[side] += 1
            changed[side] += test[0] != best
            depths.append(test[1] - depth)
            sx, sy = x["static"], y["static"]
            assert sx["dense"] - sy["dense"] == 121 and sx["psqt"] == sy["psqt"]
            units.append(sx["evaluation"] - sy["evaluation"])
        assert set(units) <= {10, 11}
        tallies[str(limit)] = {
            "sides": counts,
            "switched": changed,
            "static": dict(Counter(units)),
            "depth_change": statistics.mean(depths),
            "total": sum(changed),
        }
    return tallies


if __name__ == "__main__":
    assert __debug__ and len(sys.argv) == 4
    folder, old, ref = map(Path, sys.argv[1:])
    plan = json.loads((Path(__file__).parent / "offset.json").read_bytes())
    result = json.loads((folder / "openings.json").read_bytes())
    for tag in [result["network"], plan["inputs"]["G"]]:
        assert len(tag) == 64 and bytes.fromhex(tag)
    base = (old / (plan["inputs"]["G"] + ".bin")).read_bytes()
    new = (folder / (result["network"] + ".bin")).read_bytes()
    assert hashlib.sha256(base).hexdigest() == plan["inputs"]["G"]
    assert hashlib.sha256(new).hexdigest() == result["network"]
    assert len(base) == len(new) == 3573868
    assert new == base[:-36] + (103).to_bytes(4, "little") + base[-32:]
    raw = [json.loads(line) for line in ref.read_text().splitlines()]
    print(json.dumps(analyze(plan, result, raw), indent=2))
