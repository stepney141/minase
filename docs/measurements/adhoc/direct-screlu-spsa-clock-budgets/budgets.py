"""Replay actual clocks to compare initial time budgets, without simulating plays."""

import hashlib
import json
import sys
from collections import Counter, defaultdict
from pathlib import Path


RUNS = {
    "direct-screlu-integrated-vs-v351-stc": (6813023000000, 10000, 100),
    "direct-screlu-integrated-vs-v351-ltc": (6813024000000, 60000, 200),
}
ENGINES = {
    "candidate": (
        "a859cc8b21a3c1d861000e50b049667e4a296e53",
        "d7a1edb63e8acab062eb24cc52fb137a610ffc8a94243c7a75f42c89e13f5451",
    ),
    "baseline": (
        "6c5a844bee6918b82321807d5344560fae03a8ef",
        "415020879b9086772acb168397dfa406a1432350c151f87b635b3f271153d1a9",
    ),
}

# ExpectedPlies, MinMoves, IncrementShare, HardSoftRatio, HardRemainingShare, TimeAdvantage
V = (436, 42, 99, 755, 50, 897)
G = (286, 40, 85, 644, 44, 911)
SETTINGS = (V, G[:2] + V[2:], V[:2] + G[2:], G)


def budget(ply, own, other, inc, coeff):
    expected, minimum, share, ratio, limit, advantage = coeff
    moves = max(minimum, max(0, expected - ply) // 2)
    soft = own // moves + inc * share // 100
    factor = 1000 - advantage * max(0, other - own) // (own + other + 1)
    soft = soft * factor // 1000
    hard = max(1, min(soft * ratio // 100, own * limit // 100, own - 30))
    return min(soft, hard), hard


def turns(directory, base, inc, digest):
    paths = sorted((directory / "pairs").glob("*.json"))
    if len(paths) != 200:
        raise ValueError(directory)
    for i, path in enumerate(paths, 1):
        raw = path.read_bytes()
        digest.update(raw)
        pair = json.loads(raw)
        games = pair["games"]
        if (pair["pair_number"] != i or pair["category"] not in range(5)
                or [g["candidate_color"] for g in games] != ["black", "white"]):
            raise ValueError(path)
        for g in games:
            if g["termination"]["kind"] not in {"adjudicated_win", "adjudicated_draw", "resigned"}:
                raise ValueError(path)
            clock = [base * 1_000_000] * 2
            for ply, t in enumerate(g["turns"], len(pair["opening"]["moves"])):
                side = ply % 2
                ns, end = t["think_time_ns"], t["completed_time_ms"]
                if (t["side"] != ("black", "white")[side]
                        or t["stop_reason"] not in {"hard", "soft", "depth"}
                        or not 0 < ns <= clock[side] or type(end) is not int
                        or not 0 <= end * 1_000_000 <= ns):
                    raise ValueError((path, ply, t))
                role = "candidate" if t["side"] == g["candidate_color"] else "baseline"
                yield role, ply, clock[side] // 1_000_000, clock[1 - side] // 1_000_000, t
                clock[side] += inc * 1_000_000 - ns


def summarize(directory):
    seed, base, inc = RUNS[directory.name]
    m = json.loads((directory / "manifest.json").read_bytes())
    # A turn can record a predicted reply even with pondering disabled.
    if (m["seed"] != seed or m["ponder"] is not False or m["max_ply"] != 4096
            or m["canonical_rules"] != ["L1", "L2", "P0", "P3", "R1", "E1", "E3"]):
        raise ValueError(directory)
    control = dict(kind="time", base_ms=base, increment_ms=inc, byoyomi_ms=0)
    for role, (commit, net) in ENGINES.items():
        engine = m[role]
        if (engine["limit"] != control or engine["identity"]["hash"] != commit
                or engine["network_sha256"] != net or m["engine_threads"][role] != 1
                or [k for k, _ in engine["options"]] != ["EvalFile"]):
            raise ValueError((role, directory))

    digest = hashlib.sha256()
    result = {role: defaultdict(Counter) for role in ENGINES}
    for role, ply, own, other, t in turns(directory, base, inc, digest):
        phase = next(n for n in (100, 200, 350, 500, 4096) if ply < n)
        counts = result[role][phase]
        counts["turns"] += 1
        counts[t["stop_reason"]] += 1
        counts["spent_ns"] += t["think_time_ns"]
        # 0 uses V, 1 replaces moves-to-go, 2 replaces the other four, 3 uses G.
        for k, coeff in enumerate(SETTINGS):
            s, h = budget(ply, own, other, inc, coeff)
            counts[f"soft{k}"] += s
            counts[f"hard{k}"] += h
            counts[f"over{k}"] += int(t["completed_time_ms"] > h)
    for phases in result.values():
        phases["all"] = sum(phases.values(), Counter())
    return dict(pairs_sha256=digest.hexdigest(), roles=result)


if __name__ == "__main__":
    root = Path(sys.argv[1])
    print(json.dumps({run: summarize(root / run) for run in RUNS}, indent=2))
