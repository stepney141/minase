"""Set the two first moves before playing either continuation."""

import json
import runpy
import sys
from collections import Counter
from pathlib import Path


def pick(folder, root, api):
    cfg = root["config"](folder)
    rows = root["cases"](folder)
    assert len(rows) == 219
    seen = set()
    cases = []
    counts = Counter()
    assert len({tuple(row["key"]) for row in rows}) == len(rows)
    for row in rows:
        pair = tuple(row["key"][:2])
        if pair in seen:
            continue
        seen.add(pair)
        cases.append(row)
    assert len(cases) == len(seen) == 190
    for i, case in enumerate(cases):
        original = case["original"]
        assert not case["opening"] and len(case["moves"]) % 2 == case["side"]
        with root["player"](api, cfg, True) as p:
            trial = root["analyze"](api, p, cfg[0], case)
        top = trial["top"]
        assert len(top) == cfg[0]["multipv"] and root["opens"](case, original) == ["o7"]
        ranks = [j for j, t in enumerate(top, 1) if t["move"] == original]
        assert len(ranks) <= 1
        rank = ranks[0] if ranks else None
        alt = top[1] if rank == 1 else top[0]
        assert alt["move"] != original
        counts["first" if rank == 1 else "other" if rank else "absent"] += 1
        counts["different_kirin"] += int(bool(alt["opens"]))
        yield dict(
            index=i, **case, alternative=alt["move"], rank=rank, depth=trial["depth"], top=top
        )
    print(counts)


if __name__ == "__main__":
    folder, mod, tools = map(Path, sys.argv[1:4])
    root = runpy.run_path(str(tools / "roots.py"))
    api = runpy.run_path(str(mod))
    with (folder / "turns.jsonl").open("x") as dest:
        for row in pick(folder, root, api):
            print(json.dumps(row, separators=(",", ":")), file=dest, flush=True)
