#!/usr/bin/env python3
"""run-02の自己対局MNSD（v3/v4）から、複数手連続の投了条件と3,000手上限引き分け局の価値分布を診断する。"""

from __future__ import annotations

import argparse
import json
import struct
import time
from pathlib import Path

import numpy as np

HEADER_LEN = 152
GAME_HEADER_LEN = 161
ENTRY_FIXED_MCTS_LEN = 11
MAGIC = b"MNSD"
REASON_MAX_PLY_DRAW = 14
OUTCOME_BLACK = 0
OUTCOME_WHITE = 1
OUTCOME_DRAW = 2
VALUE_SCALE = 65535.0
QUANTIZATION_TOL = 0.5 / VALUE_SCALE + 1e-6


def parse_mnsd_games(path: Path) -> list[dict]:
    """MNSD（版3または4、MCTS教師）から各対局のメタ情報と探索済み価値列を読む。"""
    data = path.read_bytes()
    mv = memoryview(data)
    n_bytes = len(data)
    if n_bytes < HEADER_LEN:
        raise ValueError(f"{path}: truncated header")
    if mv[0:4].tobytes() != MAGIC:
        raise ValueError(f"{path}: invalid magic")
    version = struct.unpack_from("<I", mv, 4)[0]
    if version not in (3, 4):
        raise ValueError(f"{path}: unsupported MNSD version {version}")
    teacher_kind = mv[112]
    if teacher_kind != 1:
        raise ValueError(f"{path}: expected MCTS teacher_kind=1, got {teacher_kind}")
    game_count, entry_count = struct.unpack_from("<QQ", mv, 136)

    offset = HEADER_LEN
    total_entries = 0
    games_out: list[dict] = []
    prev_game_num = -1

    for _ in range(game_count):
        if offset + GAME_HEADER_LEN > n_bytes:
            raise ValueError(f"{path}: truncated game header")
        game_num, origin, outcome, end_reason, reserved, start_ply, count = struct.unpack_from(
            "<IBBBBHI", mv, offset
        )
        if reserved != 0:
            raise ValueError(f"{path}: nonzero reserved byte in game {game_num}")
        if game_num <= prev_game_num:
            raise ValueError(f"{path}: game number not increasing: {game_num} <= {prev_game_num}")
        prev_game_num = game_num
        if count == 0:
            raise ValueError(f"{path}: empty game {game_num}")
        start_side = mv[offset + 158]
        if start_side not in (0, 1):
            raise ValueError(f"{path}: invalid start_side {start_side}")
        offset += GAME_HEADER_LEN
        total_entries += count

        # 探索済み（価値あり）項目だけ価値と手数・手番を保持する
        vals = np.empty(count, dtype=np.float64)
        plies = np.empty(count, dtype=np.int32)
        sides = np.empty(count, dtype=np.uint8)
        n_valued = 0
        n_training = 0

        for k in range(count):
            if offset + ENTRY_FIXED_MCTS_LEN > n_bytes:
                raise ValueError(f"{path}: truncated entry in game {game_num}")
            _played_move, val_u16, flags, candidates, _visits = struct.unpack_from(
                "<HHBHI", mv, offset
            )
            offset += ENTRY_FIXED_MCTS_LEN
            cand_bytes = candidates * 4
            if offset + cand_bytes > n_bytes:
                raise ValueError(f"{path}: truncated candidates in game {game_num}")
            offset += cand_bytes

            absent_val = (flags & 8) != 0
            if not absent_val:
                vals[n_valued] = val_u16 / VALUE_SCALE
                plies[n_valued] = start_ply + k
                sides[n_valued] = start_side ^ (k & 1)
                n_valued += 1
            if (flags & 15) == 0 and (candidates > 0 or (flags & 16) != 0):
                n_training += 1

        games_out.append(
            {
                "game": game_num,
                "outcome": outcome,
                "end_reason": end_reason,
                "start_ply": start_ply,
                "entry_count": count,
                "training_positions": n_training,
                "values": vals[:n_valued],
                "plies": plies[:n_valued],
                "sides": sides[:n_valued],
            }
        )

    if total_entries != entry_count:
        raise ValueError(f"{path}: entry count mismatch {total_entries} != {entry_count}")
    if offset != n_bytes:
        raise ValueError(f"{path}: trailing bytes {n_bytes - offset}")

    return games_out


def sliding_window_max(arr: np.ndarray, k: int) -> np.ndarray:
    """長さkの連続窓の最大値を返す。配列長がk未満なら空配列を返す。"""
    if len(arr) < k:
        return np.empty(0, dtype=np.float64)
    if k == 1:
        return arr
    windows = np.lib.stride_tricks.sliding_window_view(arr, k)
    return windows.max(axis=1)


def bootstrap_ratio(
    sums: np.ndarray,
    counts: np.ndarray,
    replicates: int,
    seed: int,
) -> dict[str, float]:
    n_games = len(sums)
    if n_games == 0 or counts.sum() == 0:
        raise ValueError("bootstrap_ratio requires non-empty sums and positive total count")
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


def max_grid_threshold(nonloser_stats: np.ndarray, max_fp_rate: float = 0.05) -> tuple[float, float]:
    """0.005刻み（0.000〜0.320）で誤投了率（stat < theta）がmax_fp_rate以下の最大閾値を返す。"""
    best_theta = 0.0
    best_rate = 0.0
    for idx in range(1, 65):
        theta = round(0.005 * idx, 6)
        rate = float(np.mean(nonloser_stats < theta))
        if rate <= max_fp_rate:
            best_theta = theta
            best_rate = rate
        else:
            break
    return best_theta, best_rate


def quantiles_summary(arr: np.ndarray) -> dict[str, float]:
    if len(arr) == 0:
        return {"count": 0}
    q10, q25, q50, q75, q90 = np.percentile(arr, [10, 25, 50, 75, 90])
    return {
        "count": int(len(arr)),
        "mean": float(np.mean(arr)),
        "min": float(np.min(arr)),
        "q10": float(q10),
        "q25": float(q25),
        "median": float(q50),
        "q75": float(q75),
        "q90": float(q90),
        "max": float(np.max(arr)),
    }


def adv_bands(arr: np.ndarray) -> dict[str, dict[str, float | int]]:
    """有利側勝率 max(v, 1-v) in [0.5, 1.0] の帯別分布を返す。"""
    n = len(arr)
    specs = [
        ("[0.5, 0.6)", 0.5, 0.6, False),
        ("[0.6, 0.7)", 0.6, 0.7, False),
        ("[0.7, 0.8)", 0.7, 0.8, False),
        ("[0.8, 0.9)", 0.8, 0.9, False),
        ("[0.9, 1.0]", 0.9, 1.0, True),
    ]
    out: dict[str, dict[str, float | int]] = {}
    for label, lo, hi, inc_hi in specs:
        if inc_hi:
            cnt = int(np.sum((arr >= lo) & (arr <= hi)))
        else:
            cnt = int(np.sum((arr >= lo) & (arr < hi)))
        out[label] = {"count": cnt, "ratio": float(cnt / n) if n > 0 else 0.0}
    return out


def analyze_branch(
    root: Path,
    branch_dir_name: str,
    cycles: list[int],
    ks: list[int],
    seed_base: int,
) -> dict:
    total_games = 0
    total_training_positions = 0
    total_plies_all = 0
    total_no_resign_games = 0
    total_resign_wins = 0
    total_max_ply_games = 0
    total_max_ply_positions = 0
    total_max_ply_no_resign = 0
    calibration_checks = 0
    max_calibration_diff = 0.0

    # 投了禁止対局のデータ
    no_resign_games: list[dict] = []
    # 理由14（3,000手上限引き分け）のデータ
    max_ply_games: list[dict] = []

    cycle_summaries: list[dict] = []

    for cyc in cycles:
        sp_dir = root / branch_dir_name / f"cycle-{cyc:04d}" / "selfplay"
        config = json.loads((sp_dir / "config.json").read_text(encoding="utf-8"))
        summary = json.loads((sp_dir / "summary.json").read_text(encoding="utf-8"))
        calib_map = {g["game"]: g for g in summary["resign_calibration_games"]}

        cyc_games_read = 0
        cyc_train_pos = 0
        cyc_max_ply_read = 0
        cyc_no_resign_seen: set[int] = set()

        for fname in summary["training_files"]:
            parsed = parse_mnsd_games(sp_dir / fname)
            for g in parsed:
                cyc_games_read += 1
                cyc_train_pos += g["training_positions"]
                g_num = g["game"]
                is_no_resign = ((g_num - 1) % 10) == 0
                is_max_ply = g["end_reason"] == REASON_MAX_PLY_DRAW

                if is_max_ply:
                    cyc_max_ply_read += 1
                    total_max_ply_games += 1
                    total_max_ply_positions += g["training_positions"]
                    if is_no_resign:
                        total_max_ply_no_resign += 1

                    vals = g["values"]
                    plies = g["plies"]
                    sides = g["sides"]
                    # 先手視点の価値へ変換
                    black_vals = np.where(sides == 0, vals, 1.0 - vals)
                    adv_vals = np.maximum(vals, 1.0 - vals)

                    def val_at(target_ply: int) -> tuple[float, float]:
                        idx = int(np.searchsorted(plies, target_ply))
                        if idx >= len(plies) or plies[idx] != target_ply:
                            raise ValueError(
                                f"{branch_dir_name} c{cyc} g{g_num}: missing ply {target_ply}"
                            )
                        return float(adv_vals[idx]), float(black_vals[idx])

                    adv_1000, blk_1000 = val_at(999)
                    adv_2000, blk_2000 = val_at(1999)
                    adv_last = float(adv_vals[-1])
                    blk_last = float(black_vals[-1])
                    # 終局直前20手平均と後半1,000手（ply >= 2000）平均
                    tail20_blk = float(np.mean(black_vals[-20:]))
                    tail20_adv = max(tail20_blk, 1.0 - tail20_blk)
                    tail1000_mask = plies >= 2000
                    tail1000_blk = float(np.mean(black_vals[tail1000_mask]))
                    tail1000_adv_mean = float(np.mean(adv_vals[tail1000_mask]))
                    tail1000_dir_adv = max(tail1000_blk, 1.0 - tail1000_blk)
                    # 後半1,000手で過半側が勝率0.5以上を維持した比率
                    dom_side_black = tail1000_blk >= 0.5
                    dom_consistency = float(
                        np.mean(black_vals[tail1000_mask] >= 0.5)
                        if dom_side_black
                        else np.mean(black_vals[tail1000_mask] <= 0.5)
                    )

                    max_ply_games.append(
                        {
                            "cycle": cyc,
                            "game": g_num,
                            "is_no_resign": is_no_resign,
                            "valued_plies": int(len(vals)),
                            "adv_1000": adv_1000,
                            "adv_2000": adv_2000,
                            "adv_last": adv_last,
                            "tail20_adv": tail20_adv,
                            "tail1000_adv_mean": tail1000_adv_mean,
                            "tail1000_dir_adv": tail1000_dir_adv,
                            "tail1000_dom_consistency": dom_consistency,
                            "blk_1000": blk_1000,
                            "blk_2000": blk_2000,
                            "blk_last": blk_last,
                            "tail1000_blk": tail1000_blk,
                        }
                    )

                if is_no_resign:
                    cyc_no_resign_seen.add(g_num)
                    cg = calib_map.get(g_num)
                    if cg is None:
                        raise ValueError(f"{branch_dir_name} c{cyc}: game {g_num} missing in calib")
                    # 参照値との照合（全探索手番の最小値と結果）
                    vals = g["values"]
                    sides = g["sides"]
                    b_vals = vals[sides == 0]
                    w_vals = vals[sides == 1]
                    min_b = float(np.min(b_vals))
                    min_w = float(np.min(w_vals))
                    diff_b = abs(min_b - float(cg["min_value_black"]))
                    diff_w = abs(min_w - float(cg["min_value_white"]))
                    max_calibration_diff = max(max_calibration_diff, diff_b, diff_w)
                    if diff_b > QUANTIZATION_TOL or diff_w > QUANTIZATION_TOL:
                        raise ValueError(
                            f"{branch_dir_name} c{cyc} g{g_num}: calib min mismatch "
                            f"b={diff_b:.3e} w={diff_w:.3e}"
                        )
                    expected_res = (
                        "black"
                        if g["outcome"] == OUTCOME_BLACK
                        else "white"
                        if g["outcome"] == OUTCOME_WHITE
                        else "draw"
                    )
                    if expected_res != cg["result"]:
                        raise ValueError(
                            f"{branch_dir_name} c{cyc} g{g_num}: outcome mismatch "
                            f"{expected_res} != {cg['result']}"
                        )
                    calibration_checks += 1

                    # ply >= 10 の探索済み手番のみを取り出して投了判定に使う
                    plies = g["plies"]
                    m10 = plies >= 10
                    no_resign_games.append(
                        {
                            "cycle": cyc,
                            "game": g_num,
                            "outcome": g["outcome"],
                            "end_reason": g["end_reason"],
                            "total_plies": int(len(vals)),
                            "plies10": plies[m10],
                            "vals10": vals[m10],
                            "sides10": sides[m10],
                        }
                    )

        # サイクル単位の整合性検証
        if cyc_games_read != summary["games"]:
            raise ValueError(f"{branch_dir_name} c{cyc}: games mismatch {cyc_games_read} != {summary['games']}")
        if cyc_train_pos != summary["training_positions"]:
            raise ValueError(
                f"{branch_dir_name} c{cyc}: training_positions mismatch "
                f"{cyc_train_pos} != {summary['training_positions']}"
            )
        if cyc_max_ply_read != summary["draw_reason_max_ply"]:
            raise ValueError(
                f"{branch_dir_name} c{cyc}: max_ply mismatch "
                f"{cyc_max_ply_read} != {summary['draw_reason_max_ply']}"
            )
        if cyc_no_resign_seen != set(calib_map.keys()):
            raise ValueError(f"{branch_dir_name} c{cyc}: no_resign game set mismatch")

        total_games += summary["games"]
        total_training_positions += summary["training_positions"]
        total_plies_all += summary["plies"]
        total_no_resign_games += summary["no_resign_games"]
        total_resign_wins += summary["win_reason_resignation"]
        cycle_summaries.append(
            {
                "cycle": cyc,
                "games": summary["games"],
                "training_positions": summary["training_positions"],
                "mean_plies": float(summary["plies"] / summary["games"]),
                "resign_threshold": float(config["resign_threshold"]),
                "win_reason_resignation": summary["win_reason_resignation"],
                "draw_reason_max_ply": summary["draw_reason_max_ply"],
                "no_resign_games": summary["no_resign_games"],
            }
        )

    # ---- 診断1: 複数手連続の投了条件（方式A: 同一側k回連続, 方式B: 双方連続k手番） ----
    resign_diag: dict[str, dict[str, dict]] = {"same_side": {}, "both_sides": {}}

    for mode in ("same_side", "both_sides"):
        for k in ks:
            nonloser_stats = []
            winner_only_stats = []
            loser_stats = []

            # 各対局ごとに側0・側1の窓最大列を前計算して再利用
            game_window_info = []
            for g in no_resign_games:
                p10 = g["plies10"]
                v10 = g["vals10"]
                s10 = g["sides10"]
                if mode == "same_side":
                    m_b = s10 == 0
                    m_w = s10 == 1
                    w_b = sliding_window_max(v10[m_b], k)
                    p_b = p10[m_b][k - 1 :] if len(w_b) > 0 else np.empty(0, dtype=np.int32)
                    w_w = sliding_window_max(v10[m_w], k)
                    p_w = p10[m_w][k - 1 :] if len(w_w) > 0 else np.empty(0, dtype=np.int32)
                else:
                    # 双方連続k手番で先手の負けを示す: u_black = v (黒番), 1-v (白番)
                    u_b = np.where(s10 == 0, v10, 1.0 - v10)
                    u_w = 1.0 - u_b
                    w_b = sliding_window_max(u_b, k)
                    w_w = sliding_window_max(u_w, k)
                    p_b = p10[k - 1 :] if len(w_b) > 0 else np.empty(0, dtype=np.int32)
                    p_w = p_b

                stat_b = float(np.min(w_b)) if len(w_b) > 0 else 1.0
                stat_w = float(np.min(w_w)) if len(w_w) > 0 else 1.0

                out = g["outcome"]
                if out == OUTCOME_BLACK:
                    nonloser_stats.append(stat_b)
                    winner_only_stats.append(stat_b)
                    loser_stats.append(stat_w)
                elif out == OUTCOME_WHITE:
                    nonloser_stats.append(stat_w)
                    winner_only_stats.append(stat_w)
                    loser_stats.append(stat_b)
                else:
                    nonloser_stats.append(min(stat_b, stat_w))

                game_window_info.append((g, w_b, p_b, w_w, p_w))

            nonloser_arr = np.array(nonloser_stats, dtype=np.float64)
            winner_only_arr = np.array(winner_only_stats, dtype=np.float64)
            loser_arr = np.array(loser_stats, dtype=np.float64)

            theta_grid, fp_nonloser_grid = max_grid_threshold(nonloser_arr, 0.05)
            theta_q05_nonloser = float(np.percentile(nonloser_arr, 5.0))
            theta_q05_winner = float(np.percentile(winner_only_arr, 5.0))

            # 0.005刻みの最大閾値 theta_grid と連続5%点 theta_q05_nonloser の両方で節約手数を評価
            eval_results = {}
            for label, theta in [
                ("grid_005_nonloser_5pct", theta_grid),
                ("exact_q05_nonloser", theta_q05_nonloser),
            ]:
                saved_list = []
                total_list = []
                first_plies = []
                loser_cut_plies = []
                loser_total_plies = []
                false_win = 0
                false_draw = 0
                max_ply_cut = 0
                max_ply_total = 0

                for g, w_b, p_b, w_w, p_w in game_window_info:
                    tot = g["total_plies"]
                    total_list.append(tot)
                    if g["end_reason"] == REASON_MAX_PLY_DRAW:
                        max_ply_total += 1
                    if g["outcome"] in (OUTCOME_BLACK, OUTCOME_WHITE):
                        loser_total_plies.append(tot)

                    # どちらかの側が初めて閾値を割った手数（双方同手番はあり得ないが最小を取る）
                    hit_b = np.flatnonzero(w_b < theta)
                    hit_w = np.flatnonzero(w_w < theta)
                    cand_hits = []
                    if len(hit_b) > 0:
                        cand_hits.append((int(p_b[hit_b[0]]), OUTCOME_BLACK))
                    if len(hit_w) > 0:
                        cand_hits.append((int(p_w[hit_w[0]]), OUTCOME_WHITE))

                    if cand_hits:
                        cand_hits.sort(key=lambda x: x[0])
                        cross_ply, resign_side = cand_hits[0]
                        first_plies.append(cross_ply)
                        saved = tot - cross_ply
                        saved_list.append(saved)
                        if g["outcome"] == OUTCOME_DRAW:
                            false_draw += 1
                        elif g["outcome"] == resign_side:
                            false_win += 1
                        else:
                            loser_cut_plies.append(cross_ply)
                        if g["end_reason"] == REASON_MAX_PLY_DRAW:
                            max_ply_cut += 1
                    else:
                        saved_list.append(0)

                saved_arr = np.array(saved_list, dtype=np.float64)
                total_arr = np.array(total_list, dtype=np.float64)
                seed_val = seed_base + (0 if mode == "same_side" else 100) + k * 10 + (
                    0 if label.startswith("grid") else 1
                )
                savings_boot = bootstrap_ratio(saved_arr, total_arr, 5000, seed_val)
                n_nr = len(no_resign_games)
                mean_orig = float(total_arr.mean())
                mean_after = float((total_arr - saved_arr).mean())
                eval_results[label] = {
                    "threshold": theta,
                    "crossing_games": len(first_plies),
                    "crossing_rate": float(len(first_plies) / n_nr),
                    "false_resign_winner_count": false_win,
                    "false_resign_winner_rate": float(false_win / n_nr),
                    "false_resign_draw_count": false_draw,
                    "false_resign_nonloser_count": false_win + false_draw,
                    "false_resign_nonloser_rate": float((false_win + false_draw) / n_nr),
                    "first_cross_ply_mean": float(np.mean(first_plies)) if first_plies else None,
                    "first_cross_ply_median": float(np.median(first_plies)) if first_plies else None,
                    "loser_cut_games": len(loser_cut_plies),
                    "loser_cut_rate_among_decisive": float(
                        len(loser_cut_plies) / len(loser_total_plies)
                    )
                    if loser_total_plies
                    else 0.0,
                    "loser_cut_ply_mean": float(np.mean(loser_cut_plies)) if loser_cut_plies else None,
                    "loser_cut_ply_median": float(np.median(loser_cut_plies)) if loser_cut_plies else None,
                    "mean_plies_before": mean_orig,
                    "mean_plies_after": mean_after,
                    "ply_savings_bootstrap": savings_boot,
                    "max_ply_no_resign_total": max_ply_total,
                    "max_ply_no_resign_cut": max_ply_cut,
                }

            resign_diag[mode][str(k)] = {
                "no_resign_games": len(no_resign_games),
                "decisive_games": len(winner_only_arr),
                "draw_games": len(no_resign_games) - len(winner_only_arr),
                "nonloser_stat_q05": theta_q05_nonloser,
                "winner_only_stat_q05": theta_q05_winner,
                "nonloser_stat_summary": quantiles_summary(nonloser_arr),
                "loser_stat_summary": quantiles_summary(loser_arr),
                "grid_threshold_nonloser_5pct": theta_grid,
                "grid_fp_rate_nonloser": fp_nonloser_grid,
                "evaluations": eval_results,
            }

    # ---- 診断2: 3,000手上限引き分け（終局理由コード14）の価値分布 ----
    if max_ply_games:
        adv1000 = np.array([g["adv_1000"] for g in max_ply_games], dtype=np.float64)
        adv2000 = np.array([g["adv_2000"] for g in max_ply_games], dtype=np.float64)
        advlast = np.array([g["adv_last"] for g in max_ply_games], dtype=np.float64)
        tail20 = np.array([g["tail20_adv"] for g in max_ply_games], dtype=np.float64)
        tail1000_mean = np.array([g["tail1000_adv_mean"] for g in max_ply_games], dtype=np.float64)
        tail1000_dir = np.array([g["tail1000_dir_adv"] for g in max_ply_games], dtype=np.float64)
        dom_cons = np.array([g["tail1000_dom_consistency"] for g in max_ply_games], dtype=np.float64)

        max_ply_diag = {
            "count": len(max_ply_games),
            "no_resign_count": total_max_ply_no_resign,
            "resign_enabled_count": len(max_ply_games) - total_max_ply_no_resign,
            "share_of_games": float(len(max_ply_games) / total_games),
            "share_of_training_positions": float(total_max_ply_positions / total_training_positions),
            "ply_1000": {"summary": quantiles_summary(adv1000), "bands": adv_bands(adv1000)},
            "ply_2000": {"summary": quantiles_summary(adv2000), "bands": adv_bands(adv2000)},
            "ply_last": {"summary": quantiles_summary(advlast), "bands": adv_bands(advlast)},
            "tail20_dir_adv": {"summary": quantiles_summary(tail20), "bands": adv_bands(tail20)},
            "tail1000_abs_adv_mean": {
                "summary": quantiles_summary(tail1000_mean),
                "bands": adv_bands(tail1000_mean),
            },
            "tail1000_dir_adv": {
                "summary": quantiles_summary(tail1000_dir),
                "bands": adv_bands(tail1000_dir),
            },
            "tail1000_dominant_side_consistency": quantiles_summary(dom_cons),
            "share_tail1000_dir_ge_070": float(np.mean(tail1000_dir >= 0.70)),
            "share_tail1000_dir_ge_080": float(np.mean(tail1000_dir >= 0.80)),
            "share_tail1000_dir_lt_060": float(np.mean(tail1000_dir < 0.60)),
            "share_ply2000_ge_070": float(np.mean(adv2000 >= 0.70)),
            "share_plylast_ge_070": float(np.mean(advlast >= 0.70)),
        }
    else:
        max_ply_diag = {"count": 0}

    return {
        "branch": branch_dir_name,
        "cycles": cycles,
        "totals": {
            "games": total_games,
            "training_positions": total_training_positions,
            "plies": total_plies_all,
            "mean_plies": float(total_plies_all / total_games),
            "no_resign_games": total_no_resign_games,
            "win_reason_resignation": total_resign_wins,
            "resignation_rate_among_resign_enabled": float(
                total_resign_wins / (total_games - total_no_resign_games)
            ),
            "max_ply_draw_games": total_max_ply_games,
            "max_ply_draw_positions": total_max_ply_positions,
            "max_ply_draw_position_share": float(total_max_ply_positions / total_training_positions),
            "calibration_games_verified": calibration_checks,
            "max_calibration_min_diff": max_calibration_diff,
        },
        "cycle_summaries": cycle_summaries,
        "resign_consecutive_diagnostics": resign_diag,
        "max_ply_draw_diagnostics": max_ply_diag,
    }


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument(
        "--root",
        type=Path,
        default=Path("/mnt/synology_nas/minase/alphazero"),
    )
    parser.add_argument(
        "--out",
        type=Path,
        default=Path("docs/measurements/adhoc/run-02-resign-and-maxply-diagnostics/results.json"),
    )
    args = parser.parse_args()

    t0 = time.monotonic()
    cycles = list(range(102, 111))
    ks = [1, 2, 3, 4, 5]
    branches = [
        ("control-1", "minase-loop-run-02-control-1", 2027010200),
        ("b0006", "minase-loop-run-02-b0006", 2027010300),
        ("b0008", "minase-loop-run-02-b0008", 2027010400),
        ("b0011", "minase-loop-run-02-b0011", 2027010500),
    ]

    results = {
        "root": str(args.root),
        "cycles": cycles,
        "ks": ks,
        "branches": {},
    }
    for label, dirname, seed_base in branches:
        results["branches"][label] = analyze_branch(args.root, dirname, cycles, ks, seed_base)

    results["elapsed_seconds"] = time.monotonic() - t0
    args.out.parent.mkdir(parents=True, exist_ok=True)
    args.out.write_text(json.dumps(results, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")

    # 簡潔なサマリを標準出力へ表示
    print(f"Done in {results['elapsed_seconds']:.2f}s")
    for label, b in results["branches"].items():
        tot = b["totals"]
        print(
            f"\n=== {label} (cycles 102..110): games={tot['games']}, "
            f"mean_plies={tot['mean_plies']:.1f}, max_ply={tot['max_ply_draw_games']} "
            f"({tot['max_ply_draw_position_share']*100:.2f}% pos), "
            f"calib_verified={tot['calibration_games_verified']} "
            f"(max_diff={tot['max_calibration_min_diff']:.2e}) ==="
        )
        for mode in ("same_side", "both_sides"):
            print(f"  [resign {mode}]")
            for k in ks:
                d = b["resign_consecutive_diagnostics"][mode][str(k)]
                ev = d["evaluations"]["grid_005_nonloser_5pct"]
                sb = ev["ply_savings_bootstrap"]
                print(
                    f"    k={k}: q05_nl={d['nonloser_stat_q05']:.4f} "
                    f"theta={ev['threshold']:.3f} (fp={ev['false_resign_nonloser_rate']*100:.2f}%) "
                    f"loser_med={d['loser_stat_summary']['median']:.4f} "
                    f"cut={ev['crossing_rate']*100:.1f}% "
                    f"save={sb['estimate']*100:.2f}% [{sb['ci_95_low']*100:.2f},{sb['ci_95_high']*100:.2f}] "
                    f"mean_ply={ev['mean_plies_before']:.1f}->{ev['mean_plies_after']:.1f} "
                    f"maxply_cut={ev['max_ply_no_resign_cut']}/{ev['max_ply_no_resign_total']}"
                )
        mp = b["max_ply_draw_diagnostics"]
        if mp["count"] > 0:
            print(
                f"  [max_ply n={mp['count']} (no_resign={mp['no_resign_count']})]: "
                f"ply1000_med={mp['ply_1000']['summary']['median']:.3f} "
                f"ply2000_med={mp['ply_2000']['summary']['median']:.3f} "
                f"last_med={mp['ply_last']['summary']['median']:.3f} "
                f"tail1000_dir_med={mp['tail1000_dir_adv']['summary']['median']:.3f} "
                f"(>=0.7: {mp['share_tail1000_dir_ge_070']*100:.1f}%, "
                f">=0.8: {mp['share_tail1000_dir_ge_080']*100:.1f}%, "
                f"<0.6: {mp['share_tail1000_dir_lt_060']*100:.1f}%) "
                f"cons_med={mp['tail1000_dominant_side_consistency']['median']:.3f}"
            )


if __name__ == "__main__":
    main()
