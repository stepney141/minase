"""Match color, opponent and opening before comparing major-piece activity."""

import json
import runpy
import sys
from itertools import product
from math import sqrt
from pathlib import Path
from statistics import NormalDist, mean, stdev


def replay(plan, tag, mob, base):
    api = runpy.run_path(
        str(
            base.parent
            / "nnue-outcome-regression/nnue-outcome-regression-fit/placement_distance.py"
        )
    )
    price = runpy.run_path(
        str(base.parents[1] / "audits/gen3-network-against-v2-6-0-2026-12-06/analyze.py")
    )["value"]
    flags = runpy.run_path(str(base / "direct-screlu-piece-mobility/impact.py"))["indicators"]
    track = runpy.run_path(str(base / "direct-screlu-capture-value/value.py"))["track"]
    ledger = runpy.run_path(str(base / "direct-screlu-opening-switch/exchange.py"))["entries"]
    initial = api["parse_board"](api["START"])
    name = plan["folders"][tag]
    net, other = plan["labels"][tag]
    swap = net in ("j", "v")
    if swap:
        net, other = other, net
    assert other in ("j", "v") and net in ("c", "u", "g")
    rows = (mob / (name + ".jsonl")).read_bytes().splitlines()
    traces = (mob / (name + ".rays.jsonl")).read_bytes().splitlines()
    assert len(rows) == len(traces) == 400
    for i in range(200):
        pair = json.loads(Path("data/matches", name, "pairs", f"{i + 1:020d}.json").read_bytes())
        assert pair["pair_number"] == i + 1 and len(pair["games"]) == 2
        opening = pair["opening"]
        games = []
        for j, game in enumerate(pair["games"]):
            row = json.loads(rows[2 * i + j])
            side = j ^ int(swap)
            assert row["candidate"] == game["candidate_color"] == ("black", "white")[j]
            assert row["pair"] == i + 1 and row["game"] == j + 1
            assert row["outcome"] == game["termination"] and row["opening"] == opening
            pieces, _, score = flags(row, json.loads(traces[2 * i + j]), swap)
            moves = opening["moves"] + [t["response"]["usi"] for t in game["turns"]]
            assert row["plies"] == len(moves)
            paths, _ = track(api, price, initial, moves[:160], len(opening["moves"]))
            values = {}
            for h in ("100", "160"):
                a, b = [ledger(t, price) for t in paths[h]]
                values[h] = {
                    k: (1 - 2 * side) * (a[k] - b[k])
                    for k in ("net", "small", "other", "gain", "lion")
                }
            games.append(
                {
                    "pair": i + 1,
                    "side": side,
                    "opponent": other,
                    "net": net,
                    "opening": opening,
                    "score": score,
                    "inactive": pieces[2],
                    "plies": len(moves),
                    **values,
                }
            )
        scores = [g["score"] for g in games]
        if -1 in scores:
            assert pair["category"] is None
        else:
            assert 2 * sum(scores) == (4 - pair["category"] if swap else pair["category"])
        yield from games


def summarize(sample):
    rows = {(r["pair"], r["opponent"], r["side"], r["net"]): r for r in sample}
    assert len(sample) == len(rows) == 2400
    slots = list(product(("j", "v"), (0, 1)))
    common = []
    for i in range(1, 201):
        games = [rows[i, t, c, k] for t, c in slots for k in "cug"]
        assert all(g["opening"] == games[0]["opening"] for g in games)
        if all(g["score"] >= 0 for g in games):
            common.append(i)
    z = NormalDist().inv_cdf(1 - 0.025 / 8)
    output = {}
    for left, right in ("cu", "ug", "cg"):
        groups = {}
        for group in ("all", "10", "01", "11", "00"):
            if group != "all" and (left, right) != ("c", "u"):
                continue
            scores = dict.fromkeys(common, 0.0)
            matched = []
            lo = hi = 0
            for i in range(1, 201):
                for opp, side in slots:
                    a, b = rows[i, opp, side, left], rows[i, opp, side, right]
                    if group != "all" and group != str(a["inactive"]) + str(b["inactive"]):
                        continue
                    x, y = a["score"], b["score"]
                    lo += max(0, x) - (1 if y < 0 else y)
                    hi += (1 if x < 0 else x) - max(0, y)
                    if i in scores:
                        scores[i] += (x - y) / 4
                        matched.append((a, b))
            n = len(common)
            mu = mean(scores.values())
            scale = z * stdev(scores.values()) / sqrt(n)
            details = {
                "cases": len(matched),
                "difference": mu,
                "full_window": [
                    sum(min(a["plies"], b["plies"]) >= 100 for a, b in matched),
                    sum(
                        a["score"] - b["score"]
                        for a, b in matched
                        if min(a["plies"], b["plies"]) >= 100
                    ),
                ],
                "bounds": [lo / 800, hi / 800],
                "counts": [
                    sum(
                        (a["score"] > b["score"]) - (a["score"] < b["score"]) == d
                        for a, b in matched
                    )
                    for d in (1, 0, -1)
                ],
                "points": [sum(t[j]["score"] for t in matched) for j in (0, 1)],
            }
            if group != "all":
                details["interval"] = [mu - scale, mu + scale]
            if matched:
                for h in ("100", "160"):
                    details[h] = {
                        key: mean(a[h][key] - b[h][key] for a, b in matched)
                        for key in ("net", "small", "other", "gain", "lion")
                    }
            groups[group] = details
        output[left + right] = groups
    return {
        "common": common,
        "z": z,
        "scores": output,
        "early": {h: sum(r["plies"] < h for r in sample) for h in (100, 160)},
    }


def main(base, study, mob, mode):
    checks = runpy.run_path(str(study / "compare.py"))
    policy = checks["P"]
    archive = checks["read"](base / "direct-screlu-archived-recipes/combined.json")
    jobs = checks["read"](study / "allocation.json")["jobs"]
    if mode == "archive":
        plan, tags = archive, policy["discovery"]
    elif mode == "repeat":
        checks["independent"](archive)
        plan, tags = policy, policy["reused"] + policy["new_runs"]
    else:
        raise ValueError(mode)
    games = []
    for k in tags:
        checks["check"](plan, k, mode == "repeat", jobs)
        games.extend(replay(plan, k, mob, base))
    print(json.dumps(summarize(games), allow_nan=False, indent=2))


if __name__ == "__main__":
    assert __debug__
    main(*map(Path, sys.argv[1:4]), sys.argv[4])
