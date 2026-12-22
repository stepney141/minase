#!/usr/bin/env python3
"""Rust抽出器の出力(positions.bin, meta.json)から、短期価値・ソフト方策・残り手数の事前測定を集計する。"""

from __future__ import annotations

import argparse
import json
from pathlib import Path

import numpy as np

ROW_DTYPE = np.dtype(
    [
        ("game", "<u4"),
        ("ply", "<u2"),
        ("rem_to_end", "<u2"),
        ("rem_to_last_val", "<u2"),
        ("piece_count", "u1"),
        ("flags", "u1"),
        ("v", "<f4"),
        ("y", "<f4"),
        ("z", "<f4"),
        ("u_soft", "<f4"),
        ("u_main", "<f4"),
        ("tv", "<f4"),
        ("inc_unvis", "<f4"),
        ("gap", "<f4"),
    ]
)


def quantiles_summary(arr: np.ndarray) -> dict[str, float | int]:
    arr64 = arr.astype(np.float64)
    q10, q25, q50, q75, q90 = np.percentile(arr64, [10, 25, 50, 75, 90])
    return {
        "count": int(len(arr64)),
        "mean": float(arr64.mean()),
        "min": float(arr64.min()),
        "p10": float(q10),
        "p25": float(q25),
        "p50": float(q50),
        "p75": float(q75),
        "p90": float(q90),
        "max": float(arr64.max()),
    }


def bootstrap_ratio(
    sums: np.ndarray,
    counts: np.ndarray,
    replicates: int,
    seed: int,
) -> dict[str, float]:
    n_games = len(sums)
    if n_games == 0 or counts.sum() == 0:
        raise ValueError("empty input for bootstrap_ratio")
    rng = np.random.Generator(np.random.PCG64(seed))
    boot = np.empty(replicates, dtype=np.float64)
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


def bootstrap_correlation(
    game_n: np.ndarray,
    game_sx: np.ndarray,
    game_sy: np.ndarray,
    game_sxx: np.ndarray,
    game_syy: np.ndarray,
    game_sxy: np.ndarray,
    replicates: int,
    seed: int,
) -> dict[str, float]:
    def corr_from_moments(n, sx, sy, sxx, syy, sxy):
        mx = sx / n
        my = sy / n
        cov = sxy / n - mx * my
        vx = sxx / n - mx * mx
        vy = syy / n - my * my
        return cov / np.sqrt(vx * vy)

    est = float(
        corr_from_moments(
            game_n.sum(),
            game_sx.sum(),
            game_sy.sum(),
            game_sxx.sum(),
            game_syy.sum(),
            game_sxy.sum(),
        )
    )
    n_games = len(game_n)
    rng = np.random.Generator(np.random.PCG64(seed))
    boot = np.empty(replicates, dtype=np.float64)
    chunk = 1000
    for start in range(0, replicates, chunk):
        size = min(chunk, replicates - start)
        idx = rng.integers(0, n_games, size=(size, n_games))
        boot[start : start + size] = corr_from_moments(
            game_n[idx].sum(axis=1),
            game_sx[idx].sum(axis=1),
            game_sy[idx].sum(axis=1),
            game_sxx[idx].sum(axis=1),
            game_syy[idx].sum(axis=1),
            game_sxy[idx].sum(axis=1),
        )
    lo, hi = np.percentile(boot, [2.5, 97.5])
    return {
        "estimate": est,
        "se": float(boot.std(ddof=1)),
        "ci_95_low": float(lo),
        "ci_95_high": float(hi),
    }


def merge_piece_bins(bin_ids: np.ndarray, targets: np.ndarray, min_count: int = 100) -> list[tuple[set[int], float, int]]:
    """10枚刻みの区分(0..9)のうち、min_count未満の区分を隣の区分と併合し、(区分集合, 中央値, 件数)を返す。"""
    max_bin = max(int(bin_ids.max()), 9)
    groups: list[list[int]] = [[b] for b in range(max_bin + 1) if np.any(bin_ids == b)]
    # 空の区分も含めて近傍へ割り当てられるよう、まず実在する区分だけで隣と併合し、その後で全0..=10を最近傍グループへ対応づける
    def group_count(g: list[int]) -> int:
        return int(np.isin(bin_ids, g).sum())

    while len(groups) > 1:
        counts = [group_count(g) for g in groups]
        small = [i for i, c in enumerate(counts) if c < min_count]
        if not small:
            break
        i = small[0]
        if i == 0:
            groups[1] = groups[0] + groups[1]
            groups.pop(0)
        elif i == len(groups) - 1:
            groups[-2] = groups[-2] + groups[-1]
            groups.pop()
        else:
            # 件数の少ない側の隣と合わせる（同数なら下側）
            if counts[i - 1] <= counts[i + 1]:
                groups[i - 1] = groups[i - 1] + groups[i]
                groups.pop(i)
            else:
                groups[i + 1] = groups[i] + groups[i + 1]
                groups.pop(i)

    result = []
    for g in groups:
        mask = np.isin(bin_ids, g)
        med = float(np.median(targets[mask]))
        result.append((set(g), med, int(mask.sum())))
    return result


def predict_from_merged_bins(test_bins: np.ndarray, merged: list[tuple[set[int], float, int]]) -> np.ndarray:
    # 学習側に一度も出なかった区分値がテスト側に出た場合は最も近い区分のグループへ割り当てる
    bin_to_med: dict[int, float] = {}
    all_known: list[tuple[int, float]] = []
    for g_set, med, _ in merged:
        for b in g_set:
            bin_to_med[b] = med
            all_known.append((b, med))
    preds = np.empty(len(test_bins), dtype=np.float64)
    for b_val in np.unique(test_bins):
        b_int = int(b_val)
        if b_int in bin_to_med:
            med = bin_to_med[b_int]
        else:
            nearest = min(all_known, key=lambda pair: abs(pair[0] - b_int))[1]
            med = nearest
        preds[test_bins == b_val] = med
    return preds


def huber_loss(d: np.ndarray) -> np.ndarray:
    ad = np.abs(d)
    return np.where(ad <= 0.5, 0.5 * d * d, 0.5 * (ad - 0.25))


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--raw-dir", type=Path, required=True)
    parser.add_argument("--out", type=Path, required=True)
    args = parser.parse_args()

    meta = json.loads((args.raw_dir / "meta.json").read_text(encoding="utf-8"))
    rows = np.fromfile(args.raw_dir / "positions.bin", dtype=ROW_DTYPE)
    if len(rows) != meta["total_training_positions"]:
        raise ValueError(f"row count mismatch: {len(rows)} != {meta['total_training_positions']}")

    is_val = (rows["flags"] & 1) != 0
    no_resign = (rows["flags"] & 2) != 0
    ml_elig = (rows["flags"] & 4) != 0
    full_vis = (rows["flags"] & 8) != 0

    games_meta = meta["games"]
    distinct_games, g_starts, g_counts = np.unique(rows["game"], return_index=True, return_counts=True)

    # 1. 短期の価値 (short-term value) の集計
    abs_yv = np.abs(rows["y"].astype(np.float64) - rows["v"].astype(np.float64))
    rem_last_val = rows["rem_to_last_val"].astype(np.int32)
    rem_end = rows["rem_to_end"].astype(np.int32)

    stv_bands_all = {}
    for label, mask in [
        ("all", np.ones(len(rows), dtype=bool)),
        ("rem_to_last_valued_0", rem_last_val == 0),
        ("rem_to_last_valued_1_to_9", (rem_last_val >= 1) & (rem_last_val <= 9)),
        ("rem_to_last_valued_10_to_29", (rem_last_val >= 10) & (rem_last_val <= 29)),
        ("rem_to_last_valued_30_to_99", (rem_last_val >= 30) & (rem_last_val <= 99)),
        ("rem_to_last_valued_100_to_299", (rem_last_val >= 100) & (rem_last_val <= 299)),
        ("rem_to_last_valued_300_plus", rem_last_val >= 300),
        ("rem_to_last_valued_30_plus", rem_last_val >= 30),
    ]:
        stv_bands_all[label] = quantiles_summary(abs_yv[mask])

    stv_bands_no_resign = {}
    for label, mask in [
        ("no_resign_all", no_resign),
        ("no_resign_rem_to_end_1_to_9", no_resign & (rem_end >= 1) & (rem_end <= 9)),
        ("no_resign_rem_to_end_10_to_29", no_resign & (rem_end >= 10) & (rem_end <= 29)),
        ("no_resign_rem_to_end_30_to_99", no_resign & (rem_end >= 30) & (rem_end <= 99)),
        ("no_resign_rem_to_end_100_to_299", no_resign & (rem_end >= 100) & (rem_end <= 299)),
        ("no_resign_rem_to_end_300_plus", no_resign & (rem_end >= 300)),
        ("no_resign_rem_to_end_30_plus", no_resign & (rem_end >= 30)),
    ]:
        stv_bands_no_resign[label] = quantiles_summary(abs_yv[mask])

    # 投了禁止対局での z - v と y - v の相関 (全手番、および 31手目以降)
    def compute_nr_corr(extra_mask: np.ndarray, seed: int) -> dict[str, float | int]:
        gn, gsx, gsy, gsxx, gsyy, gsxy = [], [], [], [], [], []
        for g, s, c in zip(distinct_games, g_starts, g_counts):
            if (int(g) - 1) % 10 != 0:
                continue
            sl = slice(s, s + c)
            m = extra_mask[sl]
            if not np.any(m):
                continue
            zv = rows["z"][sl][m].astype(np.float64) - rows["v"][sl][m].astype(np.float64)
            yv = rows["y"][sl][m].astype(np.float64) - rows["v"][sl][m].astype(np.float64)
            gn.append(float(len(zv)))
            gsx.append(float(zv.sum()))
            gsy.append(float(yv.sum()))
            gsxx.append(float((zv * zv).sum()))
            gsyy.append(float((yv * yv).sum()))
            gsxy.append(float((zv * yv).sum()))
        res = bootstrap_correlation(
            np.array(gn),
            np.array(gsx),
            np.array(gsy),
            np.array(gsxx),
            np.array(gsyy),
            np.array(gsxy),
            10_000,
            seed,
        )
        res["games"] = len(gn)
        res["positions"] = int(sum(gn))
        return res

    stv_corr_all = compute_nr_corr(np.ones(len(rows), dtype=bool), 20261222)
    stv_corr_ply30 = compute_nr_corr(rows["ply"] >= 30, 20261223)

    # 2. ソフト方策 (soft policy) の関門集計
    fv_rows = rows[full_vis]
    n_fv = len(fv_rows)
    if n_fv != meta["full_visit_positions"]:
        raise ValueError("full_visit_positions mismatch")

    g_soft_sums = []
    g_main_sums = []
    g_tv_sums = []
    g_inc_unvis_sums = []
    g_fv_counts = []
    for s, c in zip(g_starts, g_counts):
        sl = rows[s : s + c]
        m = (sl["flags"] & 8) != 0
        if np.any(m):
            sub = sl[m]
            g_soft_sums.append(float(sub["u_soft"].astype(np.float64).sum()))
            g_main_sums.append(float(sub["u_main"].astype(np.float64).sum()))
            g_tv_sums.append(float(sub["tv"].astype(np.float64).sum()))
            g_inc_unvis_sums.append(float(sub["inc_unvis"].astype(np.float64).sum()))
            g_fv_counts.append(float(len(sub)))

    g_fv_counts_arr = np.array(g_fv_counts, dtype=np.float64)
    u_soft_boot = bootstrap_ratio(np.array(g_soft_sums), g_fv_counts_arr, 10_000, 20261224)
    u_main_boot = bootstrap_ratio(np.array(g_main_sums), g_fv_counts_arr, 10_000, 20261225)
    tv_boot = bootstrap_ratio(np.array(g_tv_sums), g_fv_counts_arr, 10_000, 20261226)

    tv_vals = fv_rows["tv"].astype(np.float64)
    inc_unvis_vals = fv_rows["inc_unvis"].astype(np.float64)
    pos_tv_mask = tv_vals > 1e-12
    per_pos_inc_share = float((inc_unvis_vals[pos_tv_mask] / tv_vals[pos_tv_mask]).mean())
    total_inc_share = float(inc_unvis_vals.sum() / tv_vals.sum())

    def format_bounds(acc_list: list[dict]) -> list[dict]:
        out = []
        for item in acc_list:
            out.append(
                {
                    "eps": item["eps"],
                    "ambiguous_positions": item["ambiguous_positions"],
                    "ambiguous_fraction": item["ambiguous_positions"] / n_fv,
                    "pair_boundary_low": item["pair_lo_sum"] / n_fv,
                    "pair_boundary_high": item["pair_hi_sum"] / n_fv,
                    "full_band_low": item["band_lo_sum"] / n_fv,
                    "full_band_high": item["band_hi_sum"] / n_fv,
                }
            )
        return out

    finite_gaps = fv_rows["gap"][np.isfinite(fv_rows["gap"])]

    soft_policy_summary = {
        "total_training_positions": int(len(rows)),
        "excluded_early_stop_positions": int(meta["early_stop_positions"]),
        "excluded_early_stop_fraction": float(meta["early_stop_positions"] / len(rows)),
        "included_full_visit_positions": int(n_fv),
        "single_candidate_positions": int(meta["single_candidate_full_visit_positions"]),
        "single_candidate_fraction": float(meta["single_candidate_full_visit_positions"] / n_fv),
        "positions_with_k_lt_root_moves": int(len(finite_gaps)),
        "boundary_gap_quantiles": quantiles_summary(finite_gaps),
        "unvisited_mass_soft_policy": u_soft_boot,
        "unvisited_mass_main_policy": u_main_boot,
        "total_variation_distance": tv_boot,
        "added_mass_to_unvisited_ratio_of_totals": total_inc_share,
        "added_mass_to_unvisited_mean_per_nondegenerate_position": per_pos_inc_share,
        "observed_error_bounds": format_bounds(meta["observed_eps_bounds"]),
        "grid_error_bounds": format_bounds(meta["grid_eps_bounds"]),
        "passes_under_50pct_gate": bool(u_soft_boot["estimate"] < 0.5),
    }

    # 3. 残り手数 (moves-left) の集計
    # 終局理由別・投了禁止/許可別の残り手数分布
    game_to_reason = {g["game_number"]: g["reason_name"] for g in games_meta}
    row_reasons = np.array([game_to_reason[int(g)] for g in rows["game"]])

    rem_by_reason = {}
    for reason in sorted(set(game_to_reason.values())):
        m = row_reasons == reason
        rem_by_reason[reason] = quantiles_summary(rem_end[m])

    rem_by_resign_policy = {
        "no_resign_all": quantiles_summary(rem_end[no_resign]),
        "no_resign_moves_left_eligible": quantiles_summary(rem_end[ml_elig]),
        "resign_enabled_all": quantiles_summary(rem_end[~no_resign]),
        "resign_enabled_non_resigned": quantiles_summary(rem_end[(~no_resign) & (row_reasons != "win_resignation")]),
    }

    # 対局の長さ（着手数 ply_count）と引き分け割合：投了許可のうち非投了 vs 投了禁止
    nr_games_meta = [g for g in games_meta if g["no_resign"]]
    re_nonres_meta = [g for g in games_meta if (not g["no_resign"]) and g["reason_name"] != "win_resignation"]

    def game_length_and_draw_stats(glist: list[dict]) -> dict:
        lengths = np.array([g["ply_count"] for g in glist], dtype=np.float64)
        draws_all = sum(1 for g in glist if g["result_code"] == 2)
        draws_max_ply = sum(1 for g in glist if g["reason_name"] == "draw_max_ply")
        draws_rule = draws_all - draws_max_ply
        return {
            "games": len(glist),
            "ply_quantiles": quantiles_summary(lengths),
            "draws_total": draws_all,
            "draw_fraction_total": draws_all / len(glist),
            "draws_rule": draws_rule,
            "draw_fraction_rule": draws_rule / len(glist),
            "draws_max_ply": draws_max_ply,
            "draw_fraction_max_ply": draws_max_ply / len(glist),
        }

    length_comparison = {
        "no_resign_games": game_length_and_draw_stats(nr_games_meta),
        "resign_enabled_non_resigned_games": game_length_and_draw_stats(re_nonres_meta),
    }

    # 教師を与えられる対局数・局面数と、抽出列の64局面ミクロバッチ内での件数分布
    train_mask = ~is_val
    val_mask = is_val
    train_ml_flags = ml_elig[train_mask]
    n_train_total = int(train_mask.sum())
    n_train_ml = int(train_ml_flags.sum())

    def microbatch_stats(flags_1d: np.ndarray, multiplier: int, batch_size: int, micro_size: int, seed: int) -> dict:
        rng = np.random.Generator(np.random.PCG64(seed))
        parts = [rng.permutation(len(flags_1d)) for _ in range(multiplier)]
        seq = np.concatenate(parts)
        usable = (len(seq) // batch_size) * batch_size
        seq = seq[:usable]
        mb = flags_1d[seq].reshape(-1, micro_size).sum(axis=1)
        q = quantiles_summary(mb)
        q["microbatches"] = int(len(mb))
        q["zero_count"] = int((mb == 0).sum())
        q["zero_fraction"] = float((mb == 0).mean())
        return q

    microbatch_1x = microbatch_stats(train_ml_flags, 1, 256, 64, 20261227)
    microbatch_4x = microbatch_stats(train_ml_flags, 4, 256, 64, 20261228)

    # 尺度 S = 20, 60, 100 の Huber 損失条件
    train_ml_targets = rem_end[train_mask & ml_elig].astype(np.float64)
    train_ml_median = float(np.median(train_ml_targets))
    scale_checks = {}
    chosen_scale = None
    for s_val in (20, 60, 100):
        d = (train_ml_median - train_ml_targets) / float(s_val)
        loss_sum = float(huber_loss(d).sum())
        loss_over_all_train = loss_sum / float(n_train_total)
        loss_over_ml_train = loss_sum / float(n_train_ml)
        passes = loss_over_all_train <= 1.0
        if passes and chosen_scale is None:
            chosen_scale = s_val
        scale_checks[str(s_val)] = {
            "scale": s_val,
            "train_median_moves_left": train_ml_median,
            "huber_sum_on_labeled_train": loss_sum,
            "mean_over_all_train_positions": loss_over_all_train,
            "mean_over_labeled_train_positions": loss_over_ml_train,
            "passes_le_1": passes,
        }

    # 盤上の駒数による5分割交差検証（教師を与える全対局を対局番号順に5組へ分割）
    elig_game_nums = np.array(
        sorted(g["game_number"] for g in games_meta if g["moves_left_eligible"]),
        dtype=np.uint32,
    )
    folds = np.array_split(elig_game_nums, 5)

    # 各対象対局のスライスを辞書化
    game_slices = {int(g): (int(s), int(c)) for g, s, c in zip(distinct_games, g_starts, g_counts)}

    def run_5fold_cv(fold_list: list[np.ndarray], seed: int) -> dict:
        fold_reports = []
        per_game_err_piece = {}
        per_game_err_const = {}
        per_game_cnt = {}

        for f_idx, test_games in enumerate(fold_list):
            test_set = set(int(g) for g in test_games)
            train_bins_list = []
            train_rem_list = []
            for g in elig_game_nums:
                gi = int(g)
                if gi in test_set:
                    continue
                s, c = game_slices[gi]
                train_bins_list.append(rows["piece_count"][s : s + c] // 10)
                train_rem_list.append(rem_end[s : s + c].astype(np.float64))
            tr_bins = np.concatenate(train_bins_list)
            tr_rem = np.concatenate(train_rem_list)
            const_med = float(np.median(tr_rem))
            merged = merge_piece_bins(tr_bins, tr_rem, min_count=100)

            for g in test_games:
                gi = int(g)
                s, c = game_slices[gi]
                te_bins = rows["piece_count"][s : s + c] // 10
                te_rem = rem_end[s : s + c].astype(np.float64)
                pred_piece = predict_from_merged_bins(te_bins, merged)
                err_p = np.abs(te_rem - pred_piece)
                err_c = np.abs(te_rem - const_med)
                per_game_err_piece[gi] = float(err_p.sum())
                per_game_err_const[gi] = float(err_c.sum())
                per_game_cnt[gi] = float(c)

            fold_reports.append(
                {
                    "fold": f_idx,
                    "test_games": len(test_games),
                    "train_positions": int(len(tr_rem)),
                    "constant_median": const_med,
                    "merged_bins": [
                        {
                            "bins_10_pieces": sorted(list(bset)),
                            "median_moves_left": med,
                            "train_count": cnt,
                        }
                        for bset, med, cnt in merged
                    ],
                }
            )

        ordered_g = [int(g) for g in elig_game_nums]
        ep_arr = np.array([per_game_err_piece[g] for g in ordered_g], dtype=np.float64)
        ec_arr = np.array([per_game_err_const[g] for g in ordered_g], dtype=np.float64)
        cnt_arr = np.array([per_game_cnt[g] for g in ordered_g], dtype=np.float64)
        diff_arr = ep_arr - ec_arr  # 負なら駒数予測のほうが誤差が小さい

        mae_piece = bootstrap_ratio(ep_arr, cnt_arr, 10_000, seed)
        mae_const = bootstrap_ratio(ec_arr, cnt_arr, 10_000, seed + 1)
        mae_diff = bootstrap_ratio(diff_arr, cnt_arr, 10_000, seed + 2)
        return {
            "eligible_games": len(ordered_g),
            "eligible_positions": int(cnt_arr.sum()),
            "piece_count_mae": mae_piece,
            "constant_median_mae": mae_const,
            "mae_difference_piece_minus_constant": mae_diff,
            "passes_entire_ci_below_zero": bool(mae_diff["ci_95_high"] < 0.0),
            "folds": fold_reports,
        }

    cv_contiguous = run_5fold_cv(folds, 20261230)
    cv_modulo = run_5fold_cv([elig_game_nums[i::5] for i in range(5)], 20261240)

    moves_left_summary = {
        "eligible_games_total": int(sum(1 for g in games_meta if g["moves_left_eligible"])),
        "eligible_games_train": int(
            sum(1 for g in games_meta if g["moves_left_eligible"] and not g["is_validation"])
        ),
        "eligible_games_validation": int(
            sum(1 for g in games_meta if g["moves_left_eligible"] and g["is_validation"])
        ),
        "eligible_positions_total": int(ml_elig.sum()),
        "eligible_positions_fraction_total": float(ml_elig.mean()),
        "train_positions_total": n_train_total,
        "eligible_positions_train": n_train_ml,
        "eligible_positions_fraction_train": float(n_train_ml / n_train_total),
        "validation_positions_total": int(val_mask.sum()),
        "eligible_positions_validation": int((val_mask & ml_elig).sum()),
        "remaining_plies_by_end_reason": rem_by_reason,
        "remaining_plies_by_resign_group": rem_by_resign_policy,
        "game_length_and_draw_comparison": length_comparison,
        "microbatch_64_labeled_counts_1x": microbatch_1x,
        "microbatch_64_labeled_counts_4x": microbatch_4x,
        "scale_selection": {
            "chosen_scale": chosen_scale,
            "candidates": scale_checks,
        },
        "piece_count_5fold_cv_contiguous": cv_contiguous,
        "piece_count_5fold_cv_modulo_check": {
            "piece_count_mae": cv_modulo["piece_count_mae"],
            "constant_median_mae": cv_modulo["constant_median_mae"],
            "mae_difference_piece_minus_constant": cv_modulo["mae_difference_piece_minus_constant"],
            "passes_entire_ci_below_zero": cv_modulo["passes_entire_ci_below_zero"],
        },
    }

    output = {
        "provenance": {
            "cycle_dir": meta["cycle_dir"],
            "net_path": meta["net_path"],
            "net_sha256": meta["net_sha256"],
            "generation_commit": meta["generation_commit"],
            "seed": meta["seed"],
            "simulations": meta["simulations"],
            "resign_threshold": meta["resign_threshold"],
            "max_ply": meta["max_ply"],
        },
        "summary_reconciliation": {
            "total_games": meta["total_games"],
            "total_entries": meta["total_entries"],
            "total_plies": meta["total_plies"],
            "total_training_positions": meta["total_training_positions"],
            "reason_counts": meta["reason_counts"],
            "selfplay_data_memo_1973_explanation": (
                "1379 (win_resignation) + 491 (win_mate_in_three) + 99 (draws, which already includes "
                "4 draw_max_ply) + 4 (draw_max_ply double-counted) = 1973; omitting the double-counted "
                "4 and adding 17 (win_bare_king) yields 1379 + 491 + 99 + 17 = 1986."
            ),
        },
        "reconstruction_verification": meta["verification"],
        "short_term_value": {
            "abs_diff_y_minus_v_all_games": stv_bands_all,
            "abs_diff_y_minus_v_no_resign_games": stv_bands_no_resign,
            "no_resign_correlation_z_minus_v_vs_y_minus_v_all_plies": stv_corr_all,
            "no_resign_correlation_z_minus_v_vs_y_minus_v_ply30_plus": stv_corr_ply30,
        },
        "soft_policy_gate": soft_policy_summary,
        "moves_left": moves_left_summary,
    }

    args.out.parent.mkdir(parents=True, exist_ok=True)
    args.out.write_text(json.dumps(output, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")
    print(json.dumps(output, ensure_ascii=False, indent=2))


if __name__ == "__main__":
    main()
