"""Summarize recorded clocks and completed iterations by ply, including the opening."""

import json
import statistics
import sys
from collections import Counter, defaultdict
from pathlib import Path

repository = Path(sys.argv[1])
sys.path.insert(0, str(repository / "scripts/match"))
from clock_profile import PLY_BANDS, band_label, band_of, budgets


def read(path):
    return json.loads(path.read_bytes())


def profile(folder, plan):
    manifest = read(folder / "manifest.json")
    limit = manifest["candidate"]["limit"]
    assert manifest["seed"] == plan["seed"]
    assert limit == manifest["baseline"]["limit"] and limit["kind"] == "time"
    assert all(limit[k] == plan[k] for k in ("base_ms", "increment_ms", "byoyomi_ms"))
    files = sorted((folder / "pairs").glob("*.json"))
    assert len(files) == plan["openings"]
    counts = Counter()
    turns = defaultdict(list)
    roles = ("candidate", "baseline")
    for i, path in enumerate(files, 1):
        pair = read(path)
        assert path.stem == f"{i:020}" and pair["pair_number"] == i
        if pair["category"] is None:
            counts["discarded"] += 1
            continue
        counts["valid"] += 1
        assert [g["candidate_color"] for g in pair["games"]] == ["black", "white"]
        for game in pair["games"]:
            left = {side: limit["base_ms"] * budgets.NS_PER_MS for side in budgets.COLORS}
            for ply, turn in enumerate(game["turns"], len(pair["opening"]["moves"])):
                side = turn["side"]
                assert side == ("black", "white")[ply % 2]
                role = roles[side != game["candidate_color"]]
                elapsed = turn["think_time_ns"]
                depth = turn["evaluation"]["depth"]
                assert 1 <= depth <= 256
                turns[band_of(ply), role].append((depth, elapsed, left[side], turn["stop_reason"]))
                left[side], late = budgets.advance_clock(
                    left[side], elapsed, limit["increment_ms"] * budgets.NS_PER_MS,
                    limit["byoyomi_ms"] * budgets.NS_PER_MS,
                )
                assert not late
    print(folder.name, counts)
    for band in PLY_BANDS:
        for role in roles:
            values = turns[band, role]
            depth, elapsed, left, stops = zip(*values, strict=True)
            print(
                band_label(band), role, len(depth), statistics.mean(depth),
                statistics.median(elapsed) / budgets.NS_PER_MS,
                statistics.median(left) / budgets.NS_PER_MS, dict(Counter(stops)),
            )


policy = repository / "docs/measurements/adhoc/direct-screlu-clock-parameters/policy.json"
plan = read(policy)
for name in plan["order"]:
    profile(Path("data/matches", plan["folders"][name]), plan)
