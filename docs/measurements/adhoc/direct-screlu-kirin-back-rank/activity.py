"""Inspect the opportunities of the kirin and the paired changes to its rooks and bishops."""

import json
import runpy
import subprocess
import sys
from pathlib import Path

import numpy as np


def delay(api, origin, side, moves, split):
    here = origin
    for turn, mv in enumerate(moves[:160], 1):
        src, *route = [(int(f), api["RANKS"].index(r)) for f, r in api["SQ"].findall(mv)]
        if src == here:
            assert side == (turn - 1) % 2 and turn >= split
            if mv.endswith("+"):
                return None
            here = route[-1]
            if turn > split and api["owner_square"](side, *here) == (8, 1):
                return (turn - split) // 2
        elif here in route:
            return None
    return None


def games(folder, mob, api, limit):
    start = api["parse_board"](api["START"])
    observe = runpy.run_path(str(mob / "mobility.py"))["observe"]
    events = runpy.run_path(str(mob / "events.py"))["events"]
    turns = [json.loads(t) for t in (folder / "turns.jsonl").open()]
    facts = json.loads((folder / f"facts-{limit}.json").read_bytes())
    assert len(facts) == 2 * len(turns) == 380
    for j, item in enumerate(facts):
        i, branch = divmod(j, 2)
        label = ("alternative", "original")[branch]
        split = turns[i]
        assert split["key"] == item["key"] and label == item["label"] and item["index"] == i
        record = json.loads((folder / str(limit) / f"{i:04d}-{label}.json").read_bytes())
        moves = split["moves"] + record["moves"]
        assert record["moves"][0] == split[label] and 40 <= len(moves) == item["plies"]
        assert record["status"] == item["status"]
        side = split["side"]
        watched = observe(api, moves[:160])[side]
        (origin,) = [p for p, pc in start.items() if pc == ("o", side, False)]
        history = events(api, start, moves)[origin]
        assert item["lost"] == ("lost" in history)
        assert item["took"] == ("took" in history)
        assert watched["o7"]["promoted"] == history.get("promoted")
        assert watched["o7"]["moved"] == history.get("moved")
        if label == "original":
            assert watched["o7"]["moved"] == len(split["moves"]) + 1
        zero = record["depth_zero"] if "depth_zero" in record else []
        assert all(len(split["moves"]) + 1 < t <= len(moves) for t in zero)
        wait = delay(api, origin, side, moves, len(split["moves"]) + 1)
        assert item["later_visit"] == (wait is not None)
        yield dict(moves=moves[:160], side=side, first=watched, second=None), zero, wait


def summarize(rows, program):
    raw = "".join(json.dumps(row, separators=(",", ":")) + "\n" for row, _, _ in rows)
    out = subprocess.check_output([program, "L1,L2,P0,P3,R1,E1,E3"], text=True, input=raw)
    lines = out.splitlines()
    totals = list(map(int, lines.pop().split()))
    count = sum(len(r["moves"]) for r, _, _ in rows)
    tested = sum(len(rec["destinations"]) for r, _, _ in rows for rec in r["first"].values())
    assert totals == [len(rows), count, tested] and len(lines) == len(rows)
    results = []
    for (g, zero, wait), line in zip(rows, lines, strict=True):
        table = {}
        for side, kind, file, n, blocked, defended, _, reach, target, longest in json.loads(line):
            key = kind + str(file)
            r = g["first"][key]
            assert not side and key not in table and r["file"] == file
            assert len(r["destinations"][:40]) == n and r["destinations"][:40].count(0) == blocked
            table[key] = (n, blocked, defended, reach, target, longest)
        assert len(table) == 10
        n, blocked, defended, reach, target, longest = table["o7"]
        results.append(
            dict(
                turns=n,
                blocked=blocked,
                reach=reach,
                guard=defended,
                target=target,
                blocked20=longest[0] >= 20,
                no_chance=longest[2] >= 20,
                other=any(v[-1][2] >= 20 for k, v in table.items() if k[0] in "rb"),
                promoted=g["first"]["o7"]["promoted"] is not None,
                zero_game=bool(zero),
                zero_moves=len(zero),
                guard_game=defended > 0,
                target_game=target > 0,
                next_turn=wait == 1,
                by_fifth=wait is not None and wait <= 5,
                by_160=wait is not None,
            )
        )
    observations = np.asarray([list(r.values()) for r in results]).reshape(190, 2, -1)
    rng = np.random.default_rng(1)
    weights = rng.multinomial(190, [1 / 190] * 190, 10000)
    deltas = observations[:, 0, :] - observations[:, 1, :]
    diff = deltas.mean(axis=0)
    low, high = np.percentile(weights @ deltas / 190, [2.5, 97.5], axis=0)
    measures = {}
    for j, k in enumerate(results[0]):
        measures[k] = dict(
            counts=observations[:, :, j].sum(axis=0).tolist(),
            diff=float(diff[j]),
            interval=[float(low[j]), float(high[j])],
        )
    return dict(totals=totals, measures=measures)


if __name__ == "__main__":
    d, mob, module, program = map(Path, sys.argv[1:5])
    limit = int(sys.argv[5])
    assert limit in json.loads((d / "design.json").read_bytes())["limits"]
    records = list(games(d, mob, runpy.run_path(str(module)), limit))
    print(json.dumps(summarize(records, program), allow_nan=False))
