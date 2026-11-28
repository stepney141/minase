#!/usr/bin/env python3
"""実行器の記録と借りた機械の時計から、サイクルごとの工程の切れ目の時間とその内訳を求める。

工程の切れ目の時間は、生成器の終了から学習器の開始まで、学習器の終了から照合の開始まで、
および照合の終了から次のサイクルの生成器の開始までの3つの和であり、借りた機械の時計だけで求める。
借りた機械の時計は<stem>.clock-startと<stem>.clock-endにある。
作業機の記録<cycles-dir>-trace.jsonlの時刻は、そのサイクルのclock行から求めた時計のずれの中央値で借りた機械の時刻へ直す。
ずれは「借りた機械の時刻 −（照会の前後の作業機の時刻の平均）」とする。
切れ目の各時刻を、受信と照合（receive）、送信と照合（send）、終了の検知の遅れ（detect）、その他（other）の順の優先で1つに数える。
終了の検知の遅れは、プロセスの終了から、その終了を返したstatus区間の終わりまでとする。
status行が返した状態の欄resultを持つ版（借りた機械の側で待ち合わせる実行器）では、終了コードを返した最初のstatus区間を使う。
resultを持たない版（照会の後に作業機で待つ実行器）では、同じstemのstatus区間のうち、
借りた機械の時刻に直した中点がプロセスの終了以後である最初のものを使う。照会は1秒未満で終わるので、中点の誤差は小さい。

使い方:
python3 gaps.py --trace <root>/<cycles-dir>-trace.jsonl --clocks <salvage>/<インスタンス>/az \
  --cycles-dir <cycles-dir> --first 101 --last 105 --out <JSON>
"""

import argparse
import json
from pathlib import Path
import statistics

KINDS = ("receive", "send", "detect", "other")


def arguments() -> argparse.Namespace:
    parser = argparse.ArgumentParser(description=__doc__, allow_abbrev=False)
    parser.add_argument("--trace", type=Path, required=True)
    parser.add_argument("--clocks", type=Path, required=True)
    parser.add_argument("--cycles-dir", required=True)
    parser.add_argument("--first", type=int, required=True)
    parser.add_argument("--last", type=int, required=True)
    parser.add_argument("--out", type=Path, required=True)
    return parser.parse_args()


def clock(root: Path, stem: str, edge: str) -> float:
    text = (root / f"{stem}.clock-{edge}").read_text(encoding="ascii").strip()
    return float(text)


def union_length(intervals: list[tuple[float, float]], window: tuple[float, float],
                 covered: list[tuple[float, float]]) -> tuple[float, list[tuple[float, float]]]:
    """窓の中で、既に数えた区間を除いた区間の和の長さと、数えた区間を足した列を返す。"""
    low, high = window
    clipped = sorted((max(start, low), min(end, high)) for start, end in intervals
                     if min(end, high) > max(start, low))
    merged: list[tuple[float, float]] = []
    for start, end in clipped:
        if merged and start <= merged[-1][1]:
            merged[-1] = (merged[-1][0], max(merged[-1][1], end))
        else:
            merged.append((start, end))
    length = 0.0
    for start, end in merged:
        pieces = [(start, end)]
        for done_start, done_end in covered:
            next_pieces = []
            for piece_start, piece_end in pieces:
                if done_end <= piece_start or done_start >= piece_end:
                    next_pieces.append((piece_start, piece_end))
                    continue
                if piece_start < done_start:
                    next_pieces.append((piece_start, done_start))
                if done_end < piece_end:
                    next_pieces.append((done_end, piece_end))
            pieces = next_pieces
        length += sum(piece_end - piece_start for piece_start, piece_end in pieces)
    return length, covered + merged


def main() -> None:
    options = arguments()
    rows = [json.loads(line) for line in options.trace.read_text(encoding="utf-8").splitlines()]
    offsets: dict[int, float] = {}
    for cycle in range(options.first, options.last + 2):
        samples = [row["remote"] - (row["started"] + row["ended"]) / 2
                   for row in rows if row["event"] == "clock" and row["cycle"] == cycle]
        if not samples:
            raise ValueError(f"no clock rows for cycle {cycle}")
        offsets[cycle] = statistics.median(samples)

    def remote_rows(kind: str, cycle: int) -> list[dict]:
        return [row for row in rows if row["event"] == "span" and row["kind"] == kind and row["cycle"] == cycle]

    results = []
    for cycle in range(options.first, options.last + 1):
        base = f"{options.cycles_dir}/cycle-{cycle:04d}"
        following = f"{options.cycles_dir}/cycle-{cycle + 1:04d}"
        stems = {name: f"{base}/{name}" for name in ("selfplay", "train", "check")}
        edges = {name: (clock(options.clocks, stem, "start"), clock(options.clocks, stem, "end"))
                 for name, stem in stems.items()}
        next_start = clock(options.clocks, f"{following}/selfplay", "start")
        offset = offsets[cycle]
        gaps = [("selfplay", edges["selfplay"][1], edges["train"][0]),
                ("train", edges["train"][1], edges["check"][0]),
                ("check", edges["check"][1], next_start)]
        cycle_rows = [row for row in rows if row["cycle"] in (cycle, cycle + 1)]
        spans = {kind: [(row["started"] + offsets[row["cycle"]], row["ended"] + offsets[row["cycle"]])
                        for row in cycle_rows if row["event"] == "span" and row["kind"] == kind]
                 for kind in ("receive", "send")}
        calls = [(row["started"] + offsets[row["cycle"]], row["ended"] + offsets[row["cycle"]])
                 for row in cycle_rows if row["event"] == "call"]
        parts = []
        for name, low, high in gaps:
            if high < low:
                raise ValueError(f"cycle {cycle} {name}: next process started before the previous one ended")
            status = sorted(
                ((row["started"] + offset, row["ended"] + offset, row.get("result", "absent"))
                 for row in remote_rows("status", cycle) if row["label"] == stems[name]),
                key=lambda interval: interval[0])
            detected = next((end for start, end, result in status
                             if (isinstance(result, int) if result != "absent" else (start + end) / 2 >= low)),
                            None)
            if detected is None:
                raise ValueError(f"cycle {cycle} {name}: no status call observed the end of the process")
            covered: list[tuple[float, float]] = []
            seconds = {}
            seconds["receive"], covered = union_length(spans["receive"], (low, high), covered)
            seconds["send"], covered = union_length(spans["send"], (low, high), covered)
            seconds["detect"], covered = union_length([(low, detected)], (low, high), covered)
            seconds["other"] = (high - low) - sum(seconds.values())
            parts.append({"after": name, "seconds": high - low, "detected_seconds": detected - low,
                          "breakdown": seconds,
                          "remote_calls": sum(1 for start, end in calls if low <= (start + end) / 2 < high)})
        results.append({
            "cycle": cycle, "offset_seconds": offset,
            "process_seconds": {name: end - start for name, (start, end) in edges.items()},
            "gap_seconds": sum(part["seconds"] for part in parts),
            "breakdown": {kind: sum(part["breakdown"][kind] for part in parts) for kind in KINDS},
            "remote_calls_in_gaps": sum(part["remote_calls"] for part in parts),
            "remote_calls_in_cycle": sum(1 for row in rows if row["event"] == "call" and row["cycle"] == cycle),
            "gaps": parts,
        })
    summary = {
        "cycles": [options.first, options.last],
        "median_gap_seconds": statistics.median(row["gap_seconds"] for row in results),
        "median_breakdown": {kind: statistics.median(row["breakdown"][kind] for row in results) for kind in KINDS},
        "median_gap_after": {name: statistics.median(next(part["seconds"] for part in row["gaps"]
                                                          if part["after"] == name) for row in results)
                             for name in ("selfplay", "train", "check")},
        "median_remote_calls_in_cycle": statistics.median(row["remote_calls_in_cycle"] for row in results),
        "results": results,
    }
    options.out.write_text(json.dumps(summary, indent=2) + "\n", encoding="utf-8")
    print(json.dumps({key: value for key, value in summary.items() if key != "results"}, indent=2))


if __name__ == "__main__":
    main()
