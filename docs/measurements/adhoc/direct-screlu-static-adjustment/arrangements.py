"""Check every original teacher entry for a matching piece arrangement."""

import json
import runpy
import sys
from collections import Counter
from hashlib import sha256
from pathlib import Path


def main(d):
    assert __debug__
    lib = runpy.run_path(str(d / "targets.py"))
    checked = {
        tuple(x["key"]): x
        for x in map(json.loads, (d / "targets.jsonl").read_bytes().splitlines())
    }
    plan = json.loads((d.parent / "combined.json").read_bytes())
    policy = json.loads((d / "study.json").read_bytes())
    counts = json.loads((d / "counts.json").read_bytes())
    assert counts["common"] == 0 and counts["unique"] == 1
    for seed, digest in counts["prior_sha256"].items():
        path = Path(f"data/nnue-lr-schedule-gen/generated-{seed}.bin")
        assert sha256(path.read_bytes()).hexdigest() == digest
    targets = Counter()
    visits = Counter()
    for tag in policy["cohorts"]:
        games = list(lib["games"](d, tag, plan["folders"][tag]))
        for r, b in zip(games, lib["replay"](d, games), strict=True):
            for when, (ply, fields) in b.items():
                if when == "start":
                    bit = 1
                else:
                    if tag == "gc3" and when != "lead":
                        continue
                    x = checked.pop((*r["key"], when))
                    assert x["moves"] == r["moves"][:ply]
                    bit = 2
                targets[bytes(c & 127 for c in fields)] |= bit
                visits[bit] += 1
    assert not checked
    assert visits[1] == len(policy["cohorts"]) * 400
    with (d / "boards.bin").open("xb") as out:
        for board, flags in sorted(targets.items()):
            out.write(bytes([flags]) + board)
    print(visits, Counter(targets.values()))


if __name__ == "__main__":
    main(Path(sys.argv[1]))
