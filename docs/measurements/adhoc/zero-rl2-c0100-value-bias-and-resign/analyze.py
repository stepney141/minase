#!/usr/bin/env python3
"""RL2サイクル100の自己対局MNSDから、記録した価値の上振れと投了節約率を集計する。"""

from __future__ import annotations

import argparse
import json
from pathlib import Path

import minase_mnsd_reader as reader
import numpy as np


def bootstrap_ratio(
    sums: np.ndarray,
    counts: np.ndarray,
    replicates: int,
    seed: int,
) -> dict[str, float]:
    """対局単位のリサンプリングによる比率推定量と95%信頼区間を求める。"""
    n_games = len(sums)
    if n_games == 0 or counts.sum() == 0:
        raise ValueError("bootstrap_ratio requires non-empty sums and positive total count")
    rng = np.random.Generator(np.random.PCG64(seed))
    boot = np.empty(replicates, dtype=np.float64)
    # メモリを抑えるため1,000件ずつまとめて引く
    chunk = 1000
    for start in range(0, replicates, chunk):
        size = min(chunk, replicates - start)
        idx = rng.integers(0, n_games, size=(size, n_games))
        boot[start : start + size] = sums[idx].sum(axis=1) / counts[idx].sum(axis=1)
    lo, hi = np.percentile(boot, [2.5, 97.5])
    return {
        "estimate": float(sums.sum() / counts.sum()),
        "se": float(boot.std(ddof=1)),
        "ci_95_low": float(lo),
        "ci_95_high": float(hi),
    }


def bootstrap_mean(
    values: np.ndarray,
    replicates: int,
    seed: int,
) -> dict[str, float]:
    """対局単位の一様平均のリサンプリングによる95%信頼区間を求める。"""
    n_games = len(values)
    if n_games == 0:
        raise ValueError("bootstrap_mean requires non-empty values")
    rng = np.random.Generator(np.random.PCG64(seed))
    boot = np.empty(replicates, dtype=np.float64)
    chunk = 1000
    for start in range(0, replicates, chunk):
        size = min(chunk, replicates - start)
        idx = rng.integers(0, n_games, size=(size, n_games))
        boot[start : start + size] = values[idx].mean(axis=1)
    lo, hi = np.percentile(boot, [2.5, 97.5])
    return {
        "estimate": float(values.mean()),
        "se": float(boot.std(ddof=1)),
        "ci_95_low": float(lo),
        "ci_95_high": float(hi),
    }


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument(
        "--cycle-dir",
        type=Path,
        default=Path("/mnt/synology_nas/minase/alphazero/cycles-rl2-az/cycle-0100/selfplay"),
    )
    parser.add_argument(
        "--out",
        type=Path,
        default=Path("docs/measurements/adhoc/zero-rl2-c0100-value-bias-and-resign/results.json"),
    )
    args = parser.parse_args()

    config = json.loads((args.cycle_dir / "config.json").read_text(encoding="utf-8"))
    summary = json.loads((args.cycle_dir / "summary.json").read_text(encoding="utf-8"))

    all_games = []
    all_plies = []
    all_sides = []
    all_values = []
    all_outcomes = []

    for filename in summary["training_files"]:
        path = args.cycle_dir / filename
        r = reader.read(str(path))
        all_games.append(np.frombuffer(r["games"], dtype="<u4"))
        all_plies.append(np.frombuffer(r["plies"], dtype="<u2").astype(np.int32))
        all_sides.append(np.frombuffer(r["sides"], dtype=np.uint8))
        all_values.append(np.frombuffer(r["values"], dtype="<i4").astype(np.float64) / 65535.0)
        all_outcomes.append(np.frombuffer(r["outcomes"], dtype=np.uint8))

    games = np.concatenate(all_games)
    plies = np.concatenate(all_plies)
    sides = np.concatenate(all_sides)
    values = np.concatenate(all_values)
    outcomes = np.concatenate(all_outcomes)
    scores = np.where(outcomes == 2, 0.5, (outcomes == sides).astype(np.float64))

    total_entries = len(games)
    if total_entries != summary["training_positions"] or total_entries != summary["positions"]:
        raise ValueError(
            f"entry count mismatch: read {total_entries}, summary has {summary['training_positions']}"
        )

    if total_entries - summary["win_reason_resignation"] != summary["plies"]:
        raise ValueError(
            f"ply sum mismatch: {total_entries} - {summary['win_reason_resignation']} != {summary['plies']}"
        )

    calib_games = {g["game"]: g for g in summary["resign_calibration_games"]}
    distinct_games, start_indices, counts = np.unique(
        games, return_index=True, return_counts=True
    )
    # MNSDは対局番号昇順かつ各対局内で手数昇順に並んでいることを確かめる
    if not np.all(np.diff(games) >= 0):
        raise ValueError("games array is not non-decreasing")

    no_resign_in_mnsd = {int(g) for g in distinct_games if (int(g) - 1) % 10 == 0}
    if no_resign_in_mnsd != set(calib_games.keys()):
        raise ValueError("no-resign game set differs from resign_calibration_games")
    if len(no_resign_in_mnsd) != summary["no_resign_games"]:
        raise ValueError("no_resign_games count mismatch")

    # 測定3: 投了禁止対局の31手目以降 (plies >= 30) における記録値の上振れ
    no_resign_mask = ((games - 1) % 10) == 0
    nr_ply30_mask = no_resign_mask & (plies >= 30)

    nr_games_indices = [
        (int(g), int(s), int(c))
        for g, s, c in zip(distinct_games, start_indices, counts)
        if (int(g) - 1) % 10 == 0
    ]
    resign_enabled_counts = [
        int(c) for g, c in zip(distinct_games, counts) if (int(g) - 1) % 10 != 0
    ]

    game_diff_sums = []
    game_diff_counts = []
    game_diff_means = []
    pair_diff_sums = []
    pair_counts = []

    for g, s, c in nr_games_indices:
        g_plies = plies[s : s + c]
        g_vals = values[s : s + c]
        g_scores = scores[s : s + c]
        if not np.all(np.diff(g_plies) == 1) or g_plies[0] != 0:
            raise ValueError(f"game {g} plies are not contiguous 0..{c - 1}")
        m30 = g_plies >= 30
        if np.any(m30):
            diffs = g_vals[m30] - g_scores[m30]
            game_diff_sums.append(float(diffs.sum()))
            game_diff_counts.append(int(m30.sum()))
            game_diff_means.append(float(diffs.mean()))

            adj = (g_plies[:-1] >= 30) & (g_plies[1:] == g_plies[:-1] + 1)
            if np.any(adj):
                mutual = 0.5 * (g_vals[:-1][adj] + g_vals[1:][adj] - 1.0)
                pair_diff_sums.append(float(mutual.sum()))
                pair_counts.append(int(adj.sum()))

    game_diff_sums_arr = np.array(game_diff_sums, dtype=np.float64)
    game_diff_counts_arr = np.array(game_diff_counts, dtype=np.float64)
    game_diff_means_arr = np.array(game_diff_means, dtype=np.float64)
    pair_diff_sums_arr = np.array(pair_diff_sums, dtype=np.float64)
    pair_counts_arr = np.array(pair_counts, dtype=np.float64)

    ratio_boot = bootstrap_ratio(game_diff_sums_arr, game_diff_counts_arr, 10_000, 20261205)
    unweighted_boot = bootstrap_mean(game_diff_means_arr, 10_000, 20261205)
    mutual_boot = bootstrap_ratio(pair_diff_sums_arr, pair_counts_arr, 10_000, 20261207)

    # 10帯較正と手数帯別
    deciles = []
    ece_sum = 0.0
    nr_vals_30 = values[nr_ply30_mask]
    nr_scores_30 = scores[nr_ply30_mask]
    for i in range(10):
        lo = i * 0.1
        hi = (i + 1) * 0.1
        if i < 9:
            bm = (nr_vals_30 >= lo) & (nr_vals_30 < hi)
        else:
            bm = (nr_vals_30 >= lo) & (nr_vals_30 <= 1.0)
        cnt = int(bm.sum())
        if cnt > 0:
            mv = float(nr_vals_30[bm].mean())
            ms = float(nr_scores_30[bm].mean())
            gap = mv - ms
            ece_sum += abs(gap) * cnt
        else:
            mv = ms = gap = 0.0
        deciles.append(
            {
                "bin": f"[{lo:.1f}, {hi:.1f}{']' if i == 9 else ')'}",
                "count": cnt,
                "mean_value": mv,
                "mean_score": ms,
                "mean_diff": gap,
            }
        )
    ece = ece_sum / len(nr_vals_30)

    ply_bands = []
    for label, lo, hi in [
        ("0..29", 0, 30),
        ("30..99", 30, 100),
        ("100..299", 100, 300),
        ("300+", 300, 1000000),
    ]:
        bm = no_resign_mask & (plies >= lo) & (plies < hi)
        cnt = int(bm.sum())
        mv = float(values[bm].mean())
        ms = float(scores[bm].mean())
        ply_bands.append(
            {
                "band": label,
                "count": cnt,
                "mean_value": mv,
                "mean_score": ms,
                "mean_diff": mv - ms,
            }
        )

    # 測定5: 投了の節約率と誤投了率
    threshold = float(config["resign_threshold"])
    calib_crossed = 0
    calib_winner_crossed = 0
    for g, cg in calib_games.items():
        mn = min(cg["min_value_black"], cg["min_value_white"])
        if mn < threshold:
            calib_crossed += 1
        if cg["result"] == "black" and cg["min_value_black"] < threshold:
            calib_winner_crossed += 1
        elif cg["result"] == "white" and cg["min_value_white"] < threshold:
            calib_winner_crossed += 1

    cross_plies = []
    saved_plies_list = []
    total_plies_list = []
    mnsd_crossed = 0
    false_resign_win = 0
    false_resign_draw = 0
    for g, s, c in nr_games_indices:
        g_plies = plies[s : s + c]
        g_vals = values[s : s + c]
        g_sides = sides[s : s + c]
        g_outcome = int(outcomes[s])
        total_plies_list.append(c)
        elig = (g_plies >= 10) & (g_vals < threshold)
        if np.any(elig):
            mnsd_crossed += 1
            idx0 = int(np.flatnonzero(elig)[0])
            cross_ply = int(g_plies[idx0])
            cross_side = int(g_sides[idx0])
            cross_plies.append(cross_ply)
            saved = c - cross_ply
            saved_plies_list.append(saved)
            if g_outcome == 2:
                false_resign_draw += 1
            elif g_outcome == cross_side:
                false_resign_win += 1
        else:
            saved_plies_list.append(0)

    saved_arr = np.array(saved_plies_list, dtype=np.float64)
    total_arr = np.array(total_plies_list, dtype=np.float64)
    savings_boot = bootstrap_ratio(saved_arr, total_arr, 10_000, 20261206)

    nr_total_plies = int(total_arr.sum())
    re_total_games = summary["games"] - summary["no_resign_games"]
    re_total_plies = summary["plies"] - nr_total_plies
    re_total_entries = sum(resign_enabled_counts)

    results = {
        "cycle_dir": str(args.cycle_dir),
        "config": {
            "rules": config["rules"],
            "generation_commit": config["generation_commit"],
            "network_sha256": config["network_sha256"],
            "seed": config["seed"],
            "simulations": config["simulations"],
            "resign_threshold": threshold,
            "max_ply": config["max_ply"],
        },
        "summary_counts": {
            "games": summary["games"],
            "no_resign_games": summary["no_resign_games"],
            "resign_enabled_games": re_total_games,
            "positions": summary["positions"],
            "plies": summary["plies"],
            "win_reason_resignation": summary["win_reason_resignation"],
            "resignation_rate_among_resign_enabled": summary["win_reason_resignation"] / re_total_games,
        },
        "measurement_3_value_bias": {
            "no_resign_games_total": len(nr_games_indices),
            "no_resign_games_reaching_ply30": len(game_diff_sums),
            "positions_ply30": int(nr_ply30_mask.sum()),
            "mean_value_ply30": float(nr_vals_30.mean()),
            "mean_score_ply30": float(nr_scores_30.mean()),
            "ratio_bootstrap_ply30": ratio_boot,
            "unweighted_game_mean_bootstrap_ply30": unweighted_boot,
            "adjacent_pair_count_ply30": int(pair_counts_arr.sum()),
            "adjacent_pair_mutual_optimism_bootstrap": mutual_boot,
            "ece_ply30": float(ece),
            "deciles_ply30": deciles,
            "ply_bands": ply_bands,
        },
        "measurement_5_resignation": {
            "calibration_games_total": len(calib_games),
            "calibration_min_below_threshold": calib_crossed,
            "calibration_winner_below_threshold": calib_winner_crossed,
            "calibration_winner_false_positive_rate": calib_winner_crossed / len(calib_games),
            "mnsd_games_crossing_threshold_ply10plus": mnsd_crossed,
            "mnsd_crossing_rate": mnsd_crossed / len(nr_games_indices),
            "mnsd_false_resignation_crossing_side_won": false_resign_win,
            "mnsd_false_resignation_draw": false_resign_draw,
            "mnsd_false_resignation_total": false_resign_win + false_resign_draw,
            "first_cross_ply_mean": float(np.mean(cross_plies)),
            "first_cross_ply_median": float(np.median(cross_plies)),
            "saved_plies_among_crossing_mean": float(np.mean([p for p in saved_plies_list if p > 0])),
            "saved_plies_among_crossing_median": float(np.median([p for p in saved_plies_list if p > 0])),
            "no_resign_total_plies": nr_total_plies,
            "no_resign_mean_plies": float(nr_total_plies / len(nr_games_indices)),
            "no_resign_median_plies": float(np.median(total_arr)),
            "counterfactual_saved_plies_total": int(saved_arr.sum()),
            "counterfactual_ply_savings_bootstrap": savings_boot,
            "realized_resign_enabled_total_plies": re_total_plies,
            "realized_resign_enabled_mean_plies": float(re_total_plies / re_total_games),
            "realized_resign_enabled_mean_entries": float(re_total_entries / re_total_games),
            "realized_ply_reduction_vs_no_resign": float(
                1.0 - (re_total_plies / re_total_games) / (nr_total_plies / len(nr_games_indices))
            ),
            "realized_entry_reduction_vs_no_resign": float(
                1.0 - (re_total_entries / re_total_games) / (nr_total_plies / len(nr_games_indices))
            ),
        },
    }

    args.out.parent.mkdir(parents=True, exist_ok=True)
    args.out.write_text(json.dumps(results, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")
    print(json.dumps(results, ensure_ascii=False, indent=2))


if __name__ == "__main__":
    main()
