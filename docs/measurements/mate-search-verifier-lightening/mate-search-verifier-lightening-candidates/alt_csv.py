#!/usr/bin/env python3
"""alternate.py のJSONから回別の時間と最大常駐メモリをCSVに書き出す。

python3 -B alt_csv.py results/alternate.csv <名前>=<alternate.pyのJSON>...
"""
import csv
import json
import sys

with open(sys.argv[1], "w", encoding="utf-8", newline="") as f:
    writer = csv.writer(f)
    writer.writerow(["comparison", "condition", "from", "to", "core", "side", "round",
                     "elapsed_us", "max_rss_kib", "engine_sha256"])
    for spec in sys.argv[2:]:
        name, path = spec.split("=")
        data = json.load(open(path, encoding="utf-8"))
        for side in ("base", "candidate"):
            for row in data["rounds"][side]:
                writer.writerow([name, data["condition"], data["start"], data["end"], data["core"], side,
                                 row["round"], row["elapsed_us"], row["max_rss_kib"], data["sha256"][side]])
