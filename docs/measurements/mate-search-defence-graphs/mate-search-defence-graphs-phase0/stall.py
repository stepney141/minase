#!/usr/bin/env python3
"""上界が変わらない区間を、問題ごとに100万訪問と1,000万訪問で数える。

python3 stall.py out/base-cond-m.json out/base-cond-ns.json --out out/stall

入力は measure.py のJSON。出力は指定の接頭辞に .json と .csv を付ける。
初回の exists と各 upper から数え、次の upper、最短確定、または探索終了で区間を閉じる。
訪問数がしきい値に達した時点と上界更新が同じなら、その上界は停滞に数えない。
しきい値を通過した訪問の時刻は観測していないため補間しない。
到達した場合はその累計訪問数と、以後に観測した上界更新の総数を返す。
exists を報告しない結果は上界の観測なしとし、停滞しなかった結果と区別する。
"""

from __future__ import annotations

import argparse
from pathlib import Path

from measure import read_json, write_csv, write_json

THRESHOLDS = (1_000_000, 10_000_000)
FIELDS = ("condition", "id", "hash_mib", "upper", "start_visits", "start_time_us", "end_visits",
          "end_stage", "end_stage_time_us", "threshold", "stall_visits", "later_decreases")


def intervals(record):
    events = [s for s in record["stages"] if s["name"] in ("exists", "upper", "shortest")]
    if not events:
        for threshold in THRESHOLDS:
            yield dict(threshold=threshold, end_stage="no_upper_event")
        return
    if events[0]["name"] != "exists" or any(s["name"] == "exists" for s in events[1:]):
        raise ValueError(f"{record['id']}: invalid first upper bound event")
    shortest = events[-1] if events[-1]["name"] == "shortest" else None
    if shortest:
        events.pop()
    if any(s["name"] == "shortest" for s in events):
        raise ValueError(f"{record['id']}: unexpected upper event after shortest")
    if any(a["plies"] <= b["plies"] or a["visits"] > b["visits"] for a, b in zip(events, events[1:])):
        raise ValueError(f"{record['id']}: bounds must decrease and visits must not")
    final = shortest or dict(name="end", visits=record["stats"]["visits"], time_us=None)
    if final["visits"] < events[-1]["visits"]:
        raise ValueError(f"{record['id']}: end precedes the last upper bound")
    for i, start in enumerate(events):
        subsequent = len(events) - i - 1
        end = events[i + 1] if subsequent else final
        for threshold in THRESHOLDS:
            done = start["visits"] + threshold
            stalled = done < end["visits"] or (done == end["visits"] and not subsequent)
            yield dict(upper=start["plies"], start_visits=start["visits"], start_time_us=start["time_us"],
                       end_visits=end["visits"], end_stage=end["name"], end_stage_time_us=end["time_us"],
                       threshold=threshold, stall_visits=done if stalled else None,
                       later_decreases=subsequent if stalled else None)


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("input", type=Path, nargs="+")
    parser.add_argument("--out", type=Path, required=True)
    args = parser.parse_args()
    rows = []
    seen = set()
    for source in args.input:
        data = read_json(source)
        for record in data["records"]:
            key = (data["cond"], record["id"], record["hash_mib"])
            if key in seen:
                raise ValueError(f"duplicate problem/condition/size: {key}")
            seen.add(key)
            rows.extend(dict(condition=data["cond"], id=record["id"], hash_mib=record["hash_mib"], **row)
                        for row in intervals(record))
    write_csv(args.out.with_name(args.out.name + ".csv"), FIELDS, rows)
    write_json(args.out.with_name(args.out.name + ".json"), dict(intervals=rows))


if __name__ == "__main__":
    main()
