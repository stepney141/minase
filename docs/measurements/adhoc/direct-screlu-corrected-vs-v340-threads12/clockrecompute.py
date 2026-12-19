"""Recheck two equal-clock engines and aggregate search depth and clock use, including discarded games."""
from collections import Counter, defaultdict
import json
from pathlib import Path
import sys


def collect(path, count):
    m = json.loads((path / "manifest.json").read_text())
    c = m["candidate"]["limit"]
    if c != m["baseline"]["limit"] or c["kind"] != "time" or c["byoyomi_ms"]:
        raise ValueError(c)
    base = c["base_ms"] * 10**6
    increment = c["increment_ms"] * 10**6
    stats = defaultdict(Counter)
    unreported = []
    for i in range(1, count + 1):
        p = json.loads((path / "pairs" / f"{i:020}.json").read_text())
        group = "valid" if p["category"] is not None else "discarded"
        if p["pair_number"] != i or len(p["games"]) != 2:
            raise ValueError((i, "pair"))
        if (group == "discarded") != any(g["termination"]["kind"] == "cutoff" for g in p["games"]):
            raise ValueError((i, "cutoff"))
        for game_index, game in enumerate(p["games"], 1):
            remaining = dict(candidate=base, baseline=base)
            seen = Counter()
            last_side = None
            for ply, t in enumerate(game["turns"], 1):
                if last_side == t["side"] or t["side"] not in ("black", "white"):
                    raise ValueError((i, game_index, ply))
                last_side = t["side"]
                engine = "candidate" if last_side == game["candidate_color"] else "baseline"
                cost = t["think_time_ns"]
                remaining[engine] -= cost
                if cost < 0 or remaining[engine] < 0:
                    raise ValueError((i, game_index, ply, remaining))
                remaining[engine] += increment
                first = seen[engine] == 0
                seen[engine] += 1
                e = t["evaluation"]
                if e is None:
                    if t["completed_time_ms"] is not None or t["stop_reason"] != "hard":
                        raise ValueError(t)
                    unreported.append((i, game_index, ply, engine))
                elif e["depth"] < 1 or e["bound"] != "exact" or e["perspective"] != last_side:
                    raise ValueError(e)
                for phase in ("all", "first" if first else "rest", "early" if ply <= 100 else "late"):
                    r = stats[group, engine, phase]
                    r["moves"] += 1
                    r["time_ns"] += cost
                    r["stop_" + t["stop_reason"]] += 1
                    if e is None:
                        r["missing"] += 1
                    else:
                        r["depth_sum"] += e["depth"]
            for engine, balance in remaining.items():
                total = stats[group, engine, "all"]
                total["games"] += 1
                total["end_ns"] += balance
                total["cpu_ns"] += game[engine + "_cpu_time_ns"]
    rows = {}
    for (group, engine, phase), r in sorted(stats.items()):
        if phase == "all":
            if (r["games"] * base + r["moves"] * increment - r["time_ns"]) != r["end_ns"]:
                raise ValueError("clock total")
            for a,b in [("first","rest"),("early","late")]:
                if sum((stats.get((group,engine,k),Counter()) for k in (a,b)),Counter()) != r - Counter(games=r["games"],end_ns=r["end_ns"],cpu_ns=r["cpu_ns"]):
                    raise ValueError(("sum", group,engine,a,b))
        n = r["moves"] - r["missing"]
        rows.setdefault(group, {}).setdefault(engine, {})[phase] = dict(
            r,missing=r["missing"], depth=r["depth_sum"]/n if n else None,
            time_s=r["time_ns"]/1e9, avg_ms=r["time_ns"]/1e6/r["moves"])
    return dict(rows=rows, missing=unreported)


if __name__ == "__main__":
    print(json.dumps(collect(Path("data/matches") / sys.argv[1], int(sys.argv[2])),indent=2))
