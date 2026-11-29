#!/usr/bin/env python3
"""profile_replay.pyのJSONLを集計し、時間の内訳、バッチの分布、停止理由、および重複の割合を出す。"""

from __future__ import annotations

import argparse
import json
from collections import Counter
from pathlib import Path

SECTIONS = ["prepare", "select", "replay", "evaluate", "encode", "infer", "backup", "finish"]
COUNTS = ["batches", "evaluated", "cache-hits", "batch-duplicates", "backed-up", "empty-batches",
          "end-full", "end-collision", "collisions", "end-capacity", "end-limit", "time-capped"]
DUPS = ["dup-batch", "dup-search", "dup-game"]


def summarize(path: Path) -> dict[str, object]:
    searches = [json.loads(line) for line in path.read_text().splitlines() if line]
    sums = Counter()
    sizes = Counter()
    stops = Counter()
    elapsed_ms = 0
    simulations = 0
    for search in searches:
        profile = search["profile"]
        root = search["root"]
        elapsed_ms += int(root["elapsed-ms"])
        simulations += int(root["simulations"])
        stops[profile["stop"]] += 1
        for key in [f"{s}-us" for s in SECTIONS] + COUNTS + DUPS:
            if profile.get(key, "-") != "-":
                sums[key] += int(profile[key])
        if profile["batch-sizes"] != "-":
            for item in profile["batch-sizes"].split(","):
                size, count = item.split(":")
                sizes[int(size)] += int(count)
    total_us = elapsed_ms * 1000
    batches = sum(sizes.values())
    result = {
        "file": path.name,
        "searches": len(searches),
        "simulations": simulations,
        "elapsed_ms": elapsed_ms,
        "simulations_per_second": round(simulations / (elapsed_ms / 1000), 1) if elapsed_ms else None,
        "section_share_of_elapsed": {
            s: round(sums[f"{s}-us"] / total_us, 4) for s in SECTIONS if total_us
        },
        "counts": {key: sums[key] for key in COUNTS},
        "mean_batch": round(sum(k * v for k, v in sizes.items()) / batches, 2) if batches else None,
        "batch_size_counts": dict(sorted(sizes.items())),
        "stop_reasons": dict(stops),
        "duplicate_share_of_evaluated": {
            key: round(sums[key] / sums["evaluated"], 4) for key in DUPS if sums["evaluated"]
        },
    }
    return result


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("files", type=Path, nargs="+")
    args = parser.parse_args()
    for path in args.files:
        print(json.dumps(summarize(path), ensure_ascii=False))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
