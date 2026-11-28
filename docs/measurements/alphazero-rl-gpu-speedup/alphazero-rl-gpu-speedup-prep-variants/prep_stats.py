#!/usr/bin/env python3
"""学習器の前処理の変種と現行の学習の時間を、launch-prep.pyの出力から比べる。

使い方: python3 prep_stats.py <gpu-speedup-prepのディレクトリ> <現行の名前> > prep-stats.json

各学習のログ<名前>-r<巡>.logの、保存の区間ごとの行「steps=N/200 ... positions_per_second=X」から、
2番目以降の区間（51〜200回目の更新）の時間を、区間の局面数（50回×256局面）÷positions_per_secondの和で求める。
最初の区間はコンパイルを含むので除く。
学習の時間は、各名前の3巡の中央値で比べ、短縮の割合は（現行−変種）÷現行とする。
採否の基準は、短縮が現行の学習の時間の5%を超えることである。
各学習のsummary.jsonのnetwork_sha256とdata_order_sha256も並べ、変種が現行と同じネットを学ぶことを確かめる。
"""

import json
from pathlib import Path
import re
import statistics
import sys

INTERVAL_POSITIONS = 50 * 256


def seconds(log: Path) -> float:
    rates = [float(match[1]) for match in re.finditer(r"^steps=(?:\d+)/200 .* positions_per_second=([0-9.]+)$",
                                                     log.read_text(encoding="utf-8"), re.MULTILINE)]
    if len(rates) != 4:
        raise ValueError(f"{log}: expected 4 checkpoint intervals, found {len(rates)}")
    return sum(INTERVAL_POSITIONS / rate for rate in rates[1:])


def main() -> None:
    root, baseline = Path(sys.argv[1]), sys.argv[2]
    runs = {}
    for log in sorted(root.glob("*-r[0-9].log")):
        name, round_text = log.stem.rsplit("-r", 1)
        summary = json.loads((root / log.stem / "train/summary.json").read_text(encoding="utf-8"))
        runs.setdefault(name, []).append({"round": int(round_text), "seconds": seconds(log),
                                          "network_sha256": summary["network_sha256"],
                                          "data_order_sha256": summary["data_order_sha256"]})
    medians = {name: statistics.median(row["seconds"] for row in rows) for name, rows in runs.items()}
    reference = runs[baseline][0]
    result = {name: {"runs": rows, "median_seconds": medians[name],
                     "reduction": (medians[baseline] - medians[name]) / medians[baseline],
                     "adoptable": (medians[baseline] - medians[name]) / medians[baseline] > 0.05,
                     "same_network": all(row["network_sha256"] == reference["network_sha256"] for row in rows),
                     "same_data_order": all(row["data_order_sha256"] == reference["data_order_sha256"] for row in rows)}
              for name, rows in runs.items()}
    print(json.dumps(result, indent=2))


if __name__ == "__main__":
    main()
