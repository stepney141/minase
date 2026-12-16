"""Identify the opening pairs and compare the actual ordered prefixes for all matches."""

import json
import runpy
import sys
from pathlib import Path


def omit(d, study, pair):
    import numpy as np

    lib = runpy.run_path(str(d / "summary.py"))
    auc = runpy.run_path(str(d.parent / "conversion/diagnose.py"))["auc"]
    groups, _ = lib["data"](d, study)
    draws = np.random.default_rng(1).multinomial(199, [1 / 199] * 199, 10000)
    samples = np.insert(np.vstack((np.ones(199, dtype=int), draws)), pair - 1, 0, axis=1)
    results = {}
    for tag, metric in [("rjg-60", "g+/g"), ("rug-60", "c/u")]:
        subset = [r for r in groups[tag] if r[0] != pair]
        r = lib["evaluate"]("subset", subset, study, samples, auc)
        results[tag] = [r["wins"], r["losses"], r["contrasts"][metric]]
    return results


def main(d, path):
    assert __debug__
    api = runpy.run_path(str(d / "targets.py"))
    plan = json.loads((d.parent / "combined.json").read_bytes())
    study = json.loads((d / "study.json").read_bytes())
    openings = {}
    for tag in study["cohorts"]:
        games = list(api["games"](d, tag, plan["folders"][tag]))
        for r, b in zip(games, api["replay"](d, games), strict=True):
            ply, board = b["start"]
            moves = r["moves"][:ply]
            pair = r["key"][1]
            value = ply, board, moves
            assert value == openings.setdefault(pair, value)
    assert sorted(openings) == list(range(1, 201))
    matches = []
    for entry in path.read_text().splitlines():
        head, tail = entry.split("]", 1)
        seed, number, start, elapsed, kind, raw = head.split(" ", 5)
        cells = json.loads(raw + "]")
        assert kind == "1" and len(cells) == 144
        steps = tail.split()
        assert len(steps) == int(elapsed)
        (numbered,) = [
            (k, value)
            for k, value in openings.items()
            if bytes(c & 127 for c in value[1]) == bytes(c & 127 for c in cells)
        ]
        key, (ply, board, moves) = numbered
        matches.append({
            "seed": int(seed), "game": int(number), "elapsed": int(elapsed), "start": int(start),
            "opening": key, "length": ply, "turn": (int(start) + len(steps) - ply) % 2 == 0,
            "unmasked_board": cells == board, "teacher": steps, "match": moves,
        })
    (pair,) = {r["opening"] for r in matches}
    print(json.dumps({"matches": matches, "without": omit(d, study, pair)}, allow_nan=False))


if __name__ == "__main__":
    main(*map(Path, sys.argv[1:]))
