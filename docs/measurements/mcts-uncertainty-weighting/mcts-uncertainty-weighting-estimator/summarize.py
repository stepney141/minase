#!/usr/bin/env python3
"""フェーズ1の推定器学習結果(summary.json)と対局用探索の葉の再探索結果(criterion3_and_stage1.json)を統合し、
3条件すべての判定結果を results.json へ書き出す。"""

from __future__ import annotations

import argparse
import json
from pathlib import Path

import numpy as np


def evaluate_criterion3(
    leaves: list[dict], *, resamples: int = 10_000, seed: int = 2026122301,
) -> dict:
    if not leaves:
        raise ValueError("criterion3_leaves is empty")
    unproven = [row for row in leaves if not row["is_proven_root"]]
    proven_bot = sum(1 for row in leaves if row["is_proven_root"] and row["bottom_quintile_weight"] > 0.0)
    proven_top = sum(1 for row in leaves if row["is_proven_root"] and row["top_quintile_weight"] > 0.0)
    searched_bot = sum(1 for row in leaves if row["bottom_quintile_weight"] > 0.0)
    searched_top = sum(1 for row in leaves if row["top_quintile_weight"] > 0.0)

    if not unproven:
        raise ValueError("all researched leaves had proven roots")

    game_uids = sorted({int(row["game_uid"]) for row in leaves})
    uid_to_idx = {uid: i for i, uid in enumerate(game_uids)}
    g_count = len(game_uids)

    sum_bot = np.zeros(g_count, dtype=np.float64)
    cnt_bot = np.zeros(g_count, dtype=np.float64)
    sum_top = np.zeros(g_count, dtype=np.float64)
    cnt_top = np.zeros(g_count, dtype=np.float64)

    for row in unproven:
        g = uid_to_idx[int(row["game_uid"])]
        diff = float(row["abs_diff"])
        bw = float(row["bottom_quintile_weight"])
        tw = float(row["top_quintile_weight"])
        if bw > 0.0:
            sum_bot[g] += bw * diff
            cnt_bot[g] += bw
        if tw > 0.0:
            sum_top[g] += tw * diff
            cnt_top[g] += tw

    total_bot = float(cnt_bot.sum())
    total_top = float(cnt_top.sum())
    if total_bot <= 0.0 or total_top <= 0.0:
        raise ValueError("empty bottom or top unproven quintile")

    mean_bot = float(sum_bot.sum() / total_bot)
    mean_top = float(sum_top.sum() / total_top)
    estimate = mean_top - mean_bot

    rng = np.random.default_rng(seed)
    draws = rng.integers(0, g_count, size=(resamples, g_count))
    sampled = np.empty(resamples, dtype=np.float64)
    for r, draw in enumerate(draws):
        tb = cnt_bot[draw].sum()
        tt = cnt_top[draw].sum()
        if tb <= 0.0 or tt <= 0.0:
            raise ValueError(f"bootstrap draw {r} has empty top or bottom quintile")
        sampled[r] = sum_top[draw].sum() / tt - sum_bot[draw].sum() / tb

    ci95 = np.quantile(sampled, [0.025, 0.975], method="linear").tolist()
    passes = bool(estimate > 1e-12 and ci95[0] > 1e-12)
    return {
        "game_count": g_count,
        "searched_bottom_leaves": searched_bot,
        "searched_top_leaves": searched_top,
        "excluded_proven_bottom_leaves": proven_bot,
        "excluded_proven_top_leaves": proven_top,
        "effective_unproven_bottom_weight": total_bot,
        "effective_unproven_top_weight": total_top,
        "bottom_mean_abs_q800_minus_vnet": mean_bot,
        "top_mean_abs_q800_minus_vnet": mean_top,
        "top_minus_bottom": {
            "estimate": float(estimate),
            "ci95": ci95,
        },
        "passes": passes,
    }


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--train-summary", type=Path, required=True)
    parser.add_argument("--crit3-raw", type=Path, required=True)
    parser.add_argument("--out", type=Path, required=True)
    parser.add_argument("--seed", type=int, default=2026122301)
    parser.add_argument("--resamples", type=int, default=10_000)
    args = parser.parse_args()

    train_summary = json.loads(args.train_summary.read_text(encoding="utf-8"))
    crit3_raw = json.loads(args.crit3_raw.read_text(encoding="utf-8"))

    c1 = train_summary["validation_criteria"]["criterion_1"]
    c2 = train_summary["validation_criteria"]["criterion_2"]
    c3 = evaluate_criterion3(
        crit3_raw["criterion3_leaves"], resamples=args.resamples, seed=args.seed,
    )
    all_pass = bool(c1["passes"] and c2["passes"] and c3["passes"])

    out = {
        "decision_summary": {
            "criterion_1_passes": bool(c1["passes"]),
            "criterion_2_passes": bool(c2["passes"]),
            "criterion_3_passes": bool(c3["passes"]),
            "phase1_all_criteria_pass": all_pass,
        },
        "training_summary": train_summary,
        "criterion_3": {
            "total_games": crit3_raw["total_games"],
            "total_plies": crit3_raw["total_plies"],
            "leaf_sample_seed": crit3_raw["leaf_sample_seed"],
            "bootstrap_seed": args.seed,
            "bootstrap_resamples": args.resamples,
            "total_sampled_leaves": crit3_raw["criterion3_total_sampled_leaves"],
            "distinct_error_values": crit3_raw["criterion3_distinct_error_values"],
            "researched_leaves": crit3_raw["criterion3_researched_leaves"],
            "re_search_elapsed_sec": crit3_raw["criterion3_re_search_elapsed_sec"],
            "evaluation": c3,
        },
        "stage1_preview": crit3_raw["stage1"],
        "baseline_800_summary": crit3_raw["baseline_800"],
        "self_check": crit3_raw["self_check"],
    }
    args.out.parent.mkdir(parents=True, exist_ok=True)
    args.out.write_text(json.dumps(out, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")
    print(json.dumps({
        "decision_summary": out["decision_summary"],
        "criterion_3": c3,
        "stage1_preview": {
            "m_median_sqrt_e": crit3_raw["stage1"]["m_median_sqrt_e"],
            "w_bar_mean_weight": crit3_raw["stage1"]["w_bar_mean_weight"],
            "weight_p10": crit3_raw["stage1"]["weight_w"]["p10"],
            "weight_p50": crit3_raw["stage1"]["weight_w"]["p50"],
            "weight_p90": crit3_raw["stage1"]["weight_w"]["p90"],
        },
    }, ensure_ascii=False, indent=2))


if __name__ == "__main__":
    main()
