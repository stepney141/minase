#!/usr/bin/env python3
"""mcts-puct-spsaのフェーズ1実装前診断(raw.json)から、設計書の判定規則に従ってLCBとFPU和の採否・範囲・開始値を判定する。"""

from __future__ import annotations

import argparse
from decimal import Decimal, ROUND_HALF_UP
import json
from pathlib import Path


def round_half_up(val: float) -> int:
    return int(Decimal(str(val)).quantize(Decimal("1"), rounding=ROUND_HALF_UP))


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--raw", type=Path, required=True)
    parser.add_argument("--out", type=Path, required=True)
    args = parser.parse_args()

    raw = json.loads(args.raw.read_text(encoding="utf-8"))
    b_stc, b_ltc = raw["budgets"][0], raw["budgets"][1]

    # 1. LCB の束採否判定
    r10_stc = next(x for x in b_stc["lcb"]["by_ratio"] if x["ratio_r"] == 10)[
        "diff_from_baseline_fraction"
    ]
    r10_ltc = next(x for x in b_ltc["lcb"]["by_ratio"] if x["ratio_r"] == 10)[
        "diff_from_baseline_fraction"
    ]
    r35_65_stc = b_stc["lcb"]["diff_r35_vs_r65_fraction"]

    lcb_cond1 = (r10_stc >= 0.05) and (r10_ltc >= 0.05)
    lcb_cond2 = r35_65_stc >= 0.01
    lcb_include = lcb_cond1 and lcb_cond2

    # 2. FPU の和の定義の4段階判定
    incl_stc = next(x for x in b_stc["fpu_modes"] if x["mode"] == "per_child_including_pending")
    excl_stc = next(x for x in b_stc["fpu_modes"] if x["mode"] == "per_child_excluding_pending")
    incl_ltc = next(x for x in b_ltc["fpu_modes"] if x["mode"] == "per_child_including_pending")
    excl_ltc = next(x for x in b_ltc["fpu_modes"] if x["mode"] == "per_child_excluding_pending")

    sps_incl = incl_stc["simulations_per_sec"]
    sps_excl = excl_stc["simulations_per_sec"]
    slowdown_incl_vs_excl = (sps_excl - sps_incl) / sps_excl if sps_excl > 0 else 0.0
    # 評価待ちを含める定義が含めない定義より3%を超えて少なければ含めない定義、そうでなければ含める定義
    choose_including_pending = not (slowdown_incl_vs_excl > 0.03)

    chosen_def_name = (
        "per_child_including_pending"
        if choose_including_pending
        else "per_child_excluding_pending"
    )
    chosen_stc = incl_stc if choose_including_pending else excl_stc
    chosen_ltc = incl_ltc if choose_including_pending else excl_ltc

    diff_stc = chosen_stc["best_move_diff_from_baseline_fraction"]
    diff_ltc = chosen_ltc["best_move_diff_from_baseline_fraction"]
    # 探索回数がNと2.5*Nのどちらでも最終手が現行と違う手番の割合が5%未満なら束から外す
    # (すなわち少なくとも一方で5%以上なら束に入れる; ただし両方5%以上かどうかも明示する)
    both_below_5pct = (diff_stc < 0.05) and (diff_ltc < 0.05)
    both_at_least_5pct = (diff_stc >= 0.05) and (diff_ltc >= 0.05)
    fpu_include = not both_below_5pct

    fbi = b_stc["fpu_baseline_interior"]
    rep_080 = (
        fbi["replace_fraction_including_pending_080"]
        if choose_including_pending
        else fbi["replace_fraction_excluding_pending_080"]
    )
    rep_120 = (
        fbi["replace_fraction_including_pending_120"]
        if choose_including_pending
        else fbi["replace_fraction_excluding_pending_120"]
    )
    conv_summary = (
        fbi["conversion_c_fpu_including_pending"]
        if choose_including_pending
        else fbi["conversion_c_fpu_excluding_pending"]
    )

    requires_user_consultation = False
    consultation_reasons = []
    if rep_080 < 0.05:
        c_fpu_max_usi = 80
    elif rep_120 < 0.05:
        c_fpu_max_usi = 120
    else:
        c_fpu_max_usi = None
        requires_user_consultation = True
        consultation_reasons.append("replace_fraction >= 5% even at c_fpu upper bound 1.20")

    if conv_summary["count"] == 0:
        c_fpu_start_usi = None
        requires_user_consultation = True
        consultation_reasons.append("no eligible interior selections for c_fpu conversion")
    else:
        c_fpu_start_usi = round_half_up(100.0 * conv_summary["p50"])
        if c_fpu_max_usi is not None and not (0 < c_fpu_start_usi < c_fpu_max_usi):
            requires_user_consultation = True
            consultation_reasons.append(
                f"c_fpu_start_usi={c_fpu_start_usi} is not strictly inside (0, {c_fpu_max_usi})"
            )

    decision = {
        "lcb": {
            "r10_diff_fraction_stc": r10_stc,
            "r10_diff_fraction_ltc": r10_ltc,
            "r35_vs_r65_diff_fraction_stc": r35_65_stc,
            "passes_r10_ge_5pct_both": lcb_cond1,
            "passes_r35_vs_r65_ge_1pct_stc": lcb_cond2,
            "include_in_bundle": lcb_include,
        },
        "fpu_sum": {
            "sps_including_pending_stc": sps_incl,
            "sps_excluding_pending_stc": sps_excl,
            "slowdown_including_vs_excluding": slowdown_incl_vs_excl,
            "chosen_definition": chosen_def_name,
            "best_move_diff_fraction_stc": diff_stc,
            "best_move_diff_fraction_ltc": diff_ltc,
            "both_at_least_5pct": both_at_least_5pct,
            "include_in_bundle": fpu_include,
            "replace_fraction_080_stc": rep_080,
            "replace_fraction_120_stc": rep_120,
            "conversion_median_stc": conv_summary["p50"],
            "c_fpu_range_usi": [0, c_fpu_max_usi] if fpu_include else [0, 40],
            "c_fpu_start_usi": c_fpu_start_usi if fpu_include else 27,
            "requires_user_consultation": requires_user_consultation,
            "consultation_reasons": consultation_reasons,
        },
    }

    output = {
        "decision_summary": decision,
        "raw": raw,
    }
    args.out.parent.mkdir(parents=True, exist_ok=True)
    args.out.write_text(json.dumps(output, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")
    print(json.dumps(decision, ensure_ascii=False, indent=2))


if __name__ == "__main__":
    main()
