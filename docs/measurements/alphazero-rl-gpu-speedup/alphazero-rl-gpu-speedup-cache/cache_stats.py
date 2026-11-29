#!/usr/bin/env python3
"""キャッシュの有無で行った自己対局の生成の速さと教師データの統計を集計し、設計書の2つの基準で採否を判定する。

tools/train/zeroで次のように実行する（minase_zero.dataでMNSDを読む）。
uv run --frozen python cache_stats.py <gpu-speedup-cacheのディレクトリ> > cache-stats.json

ディレクトリには、baseline-s1、cache-s1、…、cache-s3の出力ディレクトリと、それぞれの.outがある。
速さは生成器が.outに書くpositions_per_second（生成した局面数÷生成器の経過秒数）を使う。
統計はsummary.jsonのtraining_filesに含まれる塊のすべての局面（検証用の対局を含む）から求める。
- 終局の理由ごとの対局の割合：summary.jsonのwin_reason_*とdraw_reason_*を対局数で割る。投了の割合はwin_reason_resignationの割合である。
- 1局の手数：対局ごとの記録した局面のplyの最大値に1を足した値の平均と10%、50%、90%の分位点。
- 記録した価値：局面ごとの価値（0〜65,535を65,535で割った手番側の勝率）の平均と分位点。
- 方策のエントロピー：局面ごとの記録した方策（確率を65,535で割り、和で正規化した値）の自然対数によるエントロピーの平均。
- 投了を禁じた対局の最小の勝率：summary.jsonのresign_calibration_gamesの先手と後手の最小値の全体の平均。

基準1：キャッシュありの速さの中央値がキャッシュなしの中央値より大きく、その差が両条件の最大値と最小値の差のうち大きいほうを超える。
基準2：各統計について、キャッシュありの3回の平均とキャッシュなしの3回の平均の差の絶対値が、キャッシュなしの3回の最大と最小の差以下である。
"""

import json
from pathlib import Path
import re
import statistics
import sys

import numpy as np

from minase_zero.data import read_file

SEEDS = ("s1", "s2", "s3")
QUANTILES = (0.1, 0.5, 0.9)


def speed(path: Path) -> float:
    match = re.search(r"^positions_per_second: ([0-9.]+)$", path.read_text(encoding="utf-8"), re.MULTILINE)
    if match is None:
        raise ValueError(f"{path}: positions_per_second is missing")
    return float(match[1])


def run_statistics(directory: Path) -> dict[str, float]:
    summary = json.loads((directory / "summary.json").read_text(encoding="utf-8"))
    games = summary["games"]
    stats = {key: summary[key] / games for key in summary
             if key.startswith(("win_reason_", "draw_reason_")) and isinstance(summary[key], int)}
    lengths, values, entropies = [], [], []
    for index, name in enumerate(summary["training_files"]):
        data, _ = read_file(directory / name)
        keys = data.games.astype(np.int64)
        order = np.argsort(keys, kind="stable")
        unique, starts = np.unique(keys[order], return_index=True)
        lengths.append(np.maximum.reduceat(data.plies[order].astype(np.int64), starts) + 1)
        values.append(data.values.astype(np.float64) / 65_535)
        probabilities = data.policy_probabilities.astype(np.float64)
        offsets = data.policy_offsets.astype(np.int64)
        totals = np.add.reduceat(probabilities, offsets[:-1])
        normalized = probabilities / np.repeat(totals, np.diff(offsets))
        terms = np.where(normalized > 0, -normalized * np.log(np.where(normalized > 0, normalized, 1)), 0)
        entropies.append(np.add.reduceat(terms, offsets[:-1]))
    lengths, values, entropies = (np.concatenate(parts) for parts in (lengths, values, entropies))
    stats["plies_mean"] = float(lengths.mean())
    stats["value_mean"] = float(values.mean())
    for quantile in QUANTILES:
        stats[f"plies_q{int(quantile * 100)}"] = float(np.quantile(lengths, quantile))
        stats[f"value_q{int(quantile * 100)}"] = float(np.quantile(values, quantile))
    stats["policy_entropy_mean"] = float(entropies.mean())
    minima = [game[side] for game in summary["resign_calibration_games"]
              for side in ("min_value_black", "min_value_white")]
    stats["no_resign_min_value_mean"] = float(np.mean(minima))
    stats["games"] = games
    stats["training_positions"] = summary["training_positions"]
    return stats


def main() -> None:
    root = Path(sys.argv[1])
    runs = {}
    for variant in ("baseline", "cache"):
        for seed in SEEDS:
            name = f"{variant}-{seed}"
            runs[name] = {"positions_per_second": speed(root / f"{name}.out"),
                          "statistics": run_statistics(root / name)}
    speeds = {variant: [runs[f"{variant}-{seed}"]["positions_per_second"] for seed in SEEDS]
              for variant in ("baseline", "cache")}
    medians = {variant: statistics.median(values) for variant, values in speeds.items()}
    spread = max(max(values) - min(values) for values in speeds.values())
    speed_pass = medians["cache"] - medians["baseline"] > spread
    comparisons = {}
    for key in runs["baseline-s1"]["statistics"]:
        if key in ("games", "training_positions"):
            continue
        base = [runs[f"baseline-{seed}"]["statistics"][key] for seed in SEEDS]
        cache = [runs[f"cache-{seed}"]["statistics"][key] for seed in SEEDS]
        difference = abs(statistics.mean(cache) - statistics.mean(base))
        comparisons[key] = {"baseline_mean": statistics.mean(base), "cache_mean": statistics.mean(cache),
                            "difference": difference, "baseline_range": max(base) - min(base),
                            "pass": difference <= max(base) - min(base)}
    print(json.dumps({
        "runs": runs,
        "speed": {"values": speeds, "medians": medians, "largest_range": spread, "pass": speed_pass},
        "statistics": comparisons,
        "statistics_pass": all(row["pass"] for row in comparisons.values()),
        "adopt": speed_pass and all(row["pass"] for row in comparisons.values()),
    }, indent=2))


if __name__ == "__main__":
    main()
