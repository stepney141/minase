"""Follow first material leads in recorded games without adjudicating the outcomes."""

import json
import runpy
import sys
from collections import Counter
from pathlib import Path
from statistics import mean, median


def scan(legacy, api, source, moves):
    board = api["parse_board"](api["START"])
    assert len(moves) == source["plies"]
    start = len(source["opening"]["moves"])
    assert moves[:start] == source["opening"]["moves"]
    baseline = 0
    score = 0
    records = {}

    def amount(p):
        k, side, promoted = p
        return (1 - 2 * side) * legacy["value"](k.upper(), promoted)

    def near(side):
        royals = [
            p
            for p, (kind, owner, promoted) in board.items()
            if owner != side and legacy["is_royal"](kind.upper(), promoted)
        ]
        assert royals
        return sum(
            any(max(abs(f - a), abs(r - b)) <= 3 for a, b in royals)
            for (f, r), (k, o, pr) in board.items()
            if o == side and not legacy["is_royal"](k.upper(), pr)
        )

    for ply, move in enumerate(moves):
        if ply == start:
            baseline = score
        side = ply % 2
        if ply >= start:
            lead = (1 - 2 * side) * (score - baseline)
            for threshold in legacy["THRESHOLDS"]:
                if lead >= threshold and (side, threshold) not in records:
                    assert sum(map(amount, board.values())) == score
                    name = ("black", "white")[side]
                    result = source["outcome"]
                    if result["kind"] == "adjudicated_win":
                        outcome = "W" if result["winner"] == name else "L"
                    else:
                        assert result["kind"] == "adjudicated_draw", result
                        outcome = "D"
                    records[side, threshold] = {
                        "threshold": threshold,
                        "role": int(source["candidate"] != name),
                        "near": near(side),
                        "lead": lead,
                        "ply": ply,
                        "remain": len(moves) - ply,
                        "result": outcome,
                        "enemy": sum(abs(amount(p)) for p in board.values() if p[1] != side),
                    }
        src, *path = [(int(f), api["RANKS"].index(r)) for f, r in api["SQ"].findall(move)]
        man = board.pop(src)
        assert man[1] == side
        for p in path:
            if p in board:
                v = board.pop(p)
                assert v[1] != side
                score -= amount(v)
        if move.endswith("+"):
            assert not man[2]
            original = amount(man)
            man = (man[0], side, True)
            score += amount(man) - original
        board[path[-1]] = man
    assert sum(map(amount, board.values())) == score
    return list(records.values())


def summarize(sample):
    for s in range(2):
        for limit in [1500, 3000, 5000]:
            group = [v for g in sample for v in g if v["role"] == s and v["threshold"] == limit]
            by = Counter(x["result"] for x in group)
            wins = [r for r in group if r["result"] == "W"]
            yield {
                "role": s,
                "threshold": limit,
                "games": len(sample),
                "n": len(group),
                "wdl": [by[x] for x in "WDL"],
                "lost_or_drew": len(group) - len(wins),
                "near": mean(r["near"] for r in group),
                "lead": median(r["lead"] for r in group),
                "remaining": median(r["remain"] for r in wins),
                "enemy": median(r["enemy"] for r in wins),
                "both": sum(2 == sum(v["threshold"] == limit for v in g) for g in sample),
            }


def run(legacy, api, folder, out, runs):
    games = runpy.run_path(str(folder / "departures.py"))["games"]
    for run in runs:
        rows = [json.loads(s) for s in (folder / (run + ".jsonl")).read_bytes().splitlines()]
        sample = {}
        for index, (row, (moves, j)) in enumerate(zip(rows, games(api, run), strict=True)):
            assert (row["pair"], row["game"]) == (index // 2 + 1, index % 2 + 1)
            assert row["candidate"] == ("black", "white")[j]
            if row["valid"]:
                sample[row["pair"], row["game"]] = scan(legacy, api, row, moves)
        for key in sample:
            assert (key[0], 3 - key[1]) in sample
        with (out / (run + ".leads.jsonl")).open("x") as f:
            for k, v in sample.items():
                print(json.dumps([*k, v], separators=(",", ":")), file=f)
        print(json.dumps([run, list(summarize(sample.values()))]), flush=True)


if __name__ == "__main__":
    run(
        runpy.run_path(sys.argv[1]),
        runpy.run_path(sys.argv[2]),
        Path(sys.argv[3]),
        Path(sys.argv[4]),
        sys.argv[5:],
    )
