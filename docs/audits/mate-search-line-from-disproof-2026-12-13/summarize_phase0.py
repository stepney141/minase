#!/usr/bin/env python3
"""フェーズ0の測定結果を集計し、判定規則1〜3および完了条件（項目2・4・5・6・7・9）と全診断計数を出力する。"""

from __future__ import annotations

import argparse
import json
from collections import Counter, defaultdict
from pathlib import Path

LONG_5 = ("kh31", "sm48", "sns09", "sns21", "sm44")
CRIT6_CAPS = {
    "kh31": 27_171_711,
    "sm48": 24_119_857,
    "sns09": 19_539_679,
    "sns21": 15_078_313,
    "sm44": 18_232_790,
}
CRIT6_TOTAL_CAP = 50_000_000


def load_records(path: Path) -> dict[str, dict]:
    with path.open("r", encoding="utf-8") as fh:
        data = json.load(fh)
    return {r["id"]: r for r in data["records"]}


def compare_rule1(basic_l: dict[str, dict], ub_l: dict[str, dict]) -> dict:
    basic_restored = {
        pid for pid, r in basic_l.items() if r["line_status"] == "restored"
    }
    ub_restored = {
        pid for pid, r in ub_l.items() if r["line_status"] == "restored"
    }
    cond1 = basic_restored.issubset(ub_restored) and len(ub_restored) > len(
        basic_restored
    )
    same_set = basic_restored == ub_restored
    basic_s3_sum = sum(int(basic_l[pid]["stage3_visits"]) for pid in basic_restored)
    ub_s3_sum = sum(int(ub_l[pid]["stage3_visits"]) for pid in ub_restored)
    none_larger = same_set and all(
        int(ub_l[pid]["stage3_visits"]) <= int(basic_l[pid]["stage3_visits"])
        for pid in basic_restored
    )
    cond2 = same_set and (ub_s3_sum < basic_s3_sum) and none_larger
    adopt_ub = cond1 or cond2
    per_problem = {}
    for pid in LONG_5:
        per_problem[pid] = {
            "shortest_plies": basic_l[pid]["shortest_plies"],
            "stage2_upper_updates": basic_l[pid]["stage2_upper_updates"],
            "basic_restored": basic_l[pid]["line_status"] == "restored",
            "ub_restored": ub_l[pid]["line_status"] == "restored",
            "basic_stage3_visits": int(basic_l[pid]["stage3_visits"]),
            "ub_stage3_visits": int(ub_l[pid]["stage3_visits"]),
            "diff_ub_minus_basic": int(ub_l[pid]["stage3_visits"])
            - int(basic_l[pid]["stage3_visits"]),
            "basic_total_visits": int(basic_l[pid]["stats"]["visits"]),
            "ub_total_visits": int(ub_l[pid]["stats"]["visits"]),
        }
    return {
        "basic_restored_count": len(basic_restored),
        "ub_restored_count": len(ub_restored),
        "cond1_more_restored": cond1,
        "cond2_smaller_stage3_sum_and_none_larger": cond2,
        "basic_stage3_sum_on_restored": basic_s3_sum,
        "ub_stage3_sum_on_restored": ub_s3_sum,
        "adopt_upper_bound_hint": adopt_ub,
        "chosen_variant": "ubhint" if adopt_ub else "basic",
        "per_problem": per_problem,
    }


def summarize_probes(records: dict[str, dict]) -> dict:
    # 工程2で詰みの照会を行った問題（stage2_upper_updates >= 1）と行わなかった問題（== 0）に分ける
    line_end_by_group: dict[str, dict[str, Counter]] = {
        "stage2_with_proof": {"stage2": Counter(), "stage3": Counter()},
        "stage2_no_proof": {"stage2": Counter(), "stage3": Counter()},
    }
    line_end_details: list[dict] = []
    attacker_stats = Counter()
    mismatch_buckets = Counter()
    mismatch_details: list[dict] = []
    attacker_stops: list[dict] = []
    defender_sources = Counter()
    ub_fallbacks_total = 0
    ub_fallbacks_problems: list[str] = []

    for pid in sorted(records):
        r = records[pid]
        has_s2_proof = int(r["stage2_upper_updates"]) > 0
        grp = "stage2_with_proof" if has_s2_proof else "stage2_no_proof"
        probes = r["probes"]
        n_plies = r["shortest_plies"]

        prob_ub = 0
        for dl in probes["disproof_lines"]:
            ctx = dl["ctx"]
            if ctx not in ("stage2", "stage3"):
                continue
            reason = dl["end_reason"]
            detail = dl["end_detail"]
            origin = int(dl["origin_ply"])
            llen = int(dl["line_len"])
            vlim = int(dl["verify_limit"])
            ub_fb = int(dl.get("ub_fallbacks", "0"))
            prob_ub += ub_fb
            line_end_by_group[grp][ctx][reason] += 1
            line_end_details.append(
                {
                    "id": pid,
                    "group": grp,
                    "ctx": ctx,
                    "shortest_plies": n_plies,
                    "origin_ply": origin,
                    "line_len": llen,
                    "end_ply": origin + llen,
                    "verify_limit": vlim,
                    "verify_rem_at_end": vlim - llen,
                    "end_reason": reason,
                    "end_detail": detail,
                    "ub_fallbacks": ub_fb,
                }
            )
        if prob_ub > 0:
            ub_fallbacks_total += prob_ub
            ub_fallbacks_problems.append(f"{pid}({prob_ub})")

        for aq in probes["attacker_queries"]:
            if aq["ctx"] == "stage3":
                attacker_stats[aq["status"]] += 1

        for am in probes["attacker_mismatches"]:
            if am["ctx"] == "stage3":
                attacker_stats["mismatch"] += 1
                mismatch_buckets[am["bucket"]] += 1
                mismatch_details.append({"id": pid, **am})

        for ast in probes["attacker_stops"]:
            if ast["ctx"] == "stage3":
                attacker_stops.append({"id": pid, **ast})

        for ds in probes["defender_steps"]:
            if ds["ctx"] == "stage3":
                defender_sources[ds["source"]] += 1

    # 終了位置（end_ply や verify_rem_at_end）の分布も集計
    end_pos_summary: dict[str, Counter] = defaultdict(Counter)
    for item in line_end_details:
        key = f"{item['group']}:{item['ctx']}:{item['end_reason']}"
        end_pos_summary[key][
            f"origin={item['origin_ply']},end_ply={item['end_ply']},vrem={item['verify_rem_at_end']},detail={item['end_detail']}"
        ] += 1

    return {
        "line_end_counts": {
            g: {c: dict(cnt) for c, cnt in d.items()}
            for g, d in line_end_by_group.items()
        },
        "line_end_position_breakdown": {
            k: dict(v) for k, v in sorted(end_pos_summary.items())
        },
        "ub_fallbacks_total_stage2_3": ub_fallbacks_total,
        "ub_fallbacks_problems": ub_fallbacks_problems,
        "stage3_attacker_query_counts": dict(attacker_stats),
        "stage3_attacker_mismatch_buckets": dict(mismatch_buckets),
        "stage3_attacker_mismatch_details": mismatch_details,
        "stage3_attacker_stops_count": len(attacker_stops),
        "stage3_attacker_stops_details": attacker_stops,
        "stage3_defender_step_sources": dict(defender_sources),
        "line_end_details": line_end_details,
    }


def check_criteria(
    base_l: dict[str, dict],
    cand_l: dict[str, dict],
    base_m: dict[str, dict],
    cand_m: dict[str, dict],
    base_t: dict[str, dict],
    cand_t: dict[str, dict],
) -> dict:
    # 項目2: contradictions == 0（再生検証は run_phase0.py 実行時に全問通過済み）
    contradictions_sum = sum(
        int(r["stats"]["contradictions"])
        for d in (base_l, cand_l, base_m, cand_m, base_t, cand_t)
        for r in d.values()
    )
    crit2_pass = contradictions_sum == 0

    # 項目4（条件Mの分）: 最短手数を確定した問題の集合・手数・shortest受理時点の累積訪問数が一致
    base_m_exact = {
        pid for pid, r in base_m.items() if r["shortest_status"] == "exact"
    }
    cand_m_exact = {
        pid for pid, r in cand_m.items() if r["shortest_status"] == "exact"
    }
    crit4_mismatches = []
    if base_m_exact != cand_m_exact:
        crit4_mismatches.append(
            f"exact set differs: base-cand={sorted(base_m_exact - cand_m_exact)}, cand-base={sorted(cand_m_exact - base_m_exact)}"
        )
    for pid in sorted(base_m_exact & cand_m_exact):
        if base_m[pid]["shortest_plies"] != cand_m[pid]["shortest_plies"]:
            crit4_mismatches.append(
                f"{pid}: shortest_plies {base_m[pid]['shortest_plies']} != {cand_m[pid]['shortest_plies']}"
            )
        if base_m[pid]["shortest_visits"] != cand_m[pid]["shortest_visits"]:
            crit4_mismatches.append(
                f"{pid}: shortest_visits {base_m[pid]['shortest_visits']} != {cand_m[pid]['shortest_visits']}"
            )
    crit4_pass = len(crit4_mismatches) == 0

    # 項目5（条件M）: 基準が復元した全問で復元し、合計118問以上
    base_m_restored = {
        pid for pid, r in base_m.items() if r["line_status"] == "restored"
    }
    cand_m_restored = {
        pid for pid, r in cand_m.items() if r["line_status"] == "restored"
    }
    lost_m = sorted(base_m_restored - cand_m_restored)
    gained_m = sorted(cand_m_restored - base_m_restored)
    crit5_pass = (len(lost_m) == 0) and (len(cand_m_restored) >= 118)

    # 項目6（条件L）: 5問全復元、各問の工程3訪問数が上限未満、5問合計5,000万以下
    crit6_per_problem = {}
    crit6_all_restored = True
    crit6_all_under_cap = True
    crit6_s3_total = 0
    for pid in LONG_5:
        r = cand_l[pid]
        br = base_l[pid]
        restored = r["line_status"] == "restored"
        s3 = int(r["stage3_visits"])
        cap = CRIT6_CAPS[pid]
        under = s3 < cap
        crit6_all_restored = crit6_all_restored and restored
        crit6_all_under_cap = crit6_all_under_cap and under
        crit6_s3_total += s3
        crit6_per_problem[pid] = {
            "shortest_plies": r["shortest_plies"],
            "base_restored": br["line_status"] == "restored",
            "base_stage3_visits": int(br["stage3_visits"]),
            "cand_restored": restored,
            "cand_stage3_visits": s3,
            "cap": cap,
            "under_cap": under,
            "cand_visits_to_main_line": r["main_line_visits"],
            "cand_total_visits": r["stats"]["visits"],
        }
    crit6_pass = (
        crit6_all_restored
        and crit6_all_under_cap
        and (crit6_s3_total <= CRIT6_TOTAL_CAP)
    )

    # 項目7（条件T）: 基準が5分以内に復元した全問で復元し、長手数5問のうち4問以上で復元
    base_t_restored = {
        pid for pid, r in base_t.items() if r["line_status"] == "restored"
    }
    cand_t_restored = {
        pid for pid, r in cand_t.items() if r["line_status"] == "restored"
    }
    lost_t = sorted(base_t_restored - cand_t_restored)
    gained_t = sorted(cand_t_restored - base_t_restored)
    long5_t_restored = [pid for pid in LONG_5 if pid in cand_t_restored]
    long5_t_details = {
        pid: {
            "base_line_status": base_t[pid]["line_status"],
            "base_total_s": round(int(base_t[pid]["stats"]["total_us"]) / 1e6, 3),
            "cand_line_status": cand_t[pid]["line_status"],
            "cand_shortest_s": (
                round(int(cand_t[pid]["shortest_us"]) / 1e6, 3)
                if cand_t[pid]["shortest_us"] is not None
                else None
            ),
            "cand_main_line_s": (
                round(int(cand_t[pid]["main_line_us"]) / 1e6, 3)
                if cand_t[pid]["main_line_us"] is not None
                else None
            ),
            "cand_cook_status": cand_t[pid]["cook_status"],
            "cand_total_s": round(int(cand_t[pid]["stats"]["total_us"]) / 1e6, 3),
            "cand_visits": int(cand_t[pid]["stats"]["visits"]),
        }
        for pid in LONG_5
    }
    crit7_pass = (len(lost_t) == 0) and (len(long5_t_restored) >= 4)

    # 本手順の変化と余詰結論の変化（条件M、項目9相当）
    both_m_restored = sorted(base_m_restored & cand_m_restored)
    same_line_ids = []
    diff_line_details = []
    same_line_cook_mismatches = []
    for pid in both_m_restored:
        bm = base_m[pid]["moves"]
        cm = cand_m[pid]["moves"]
        bc = base_m[pid]["cook_status"]
        cc = cand_m[pid]["cook_status"]
        if bm == cm:
            same_line_ids.append(pid)
            if bc in ("found", "none") and bc != cc:
                same_line_cook_mismatches.append(
                    {"id": pid, "base_cook": bc, "cand_cook": cc}
                )
        else:
            first_diff = next(
                i for i, (a, b) in enumerate(zip(bm, cm)) if a != b
            )
            diff_line_details.append(
                {
                    "id": pid,
                    "shortest_plies": cand_m[pid]["shortest_plies"],
                    "first_diff_ply_0based": first_diff,
                    "first_diff_move_number_1based": first_diff + 1,
                    "first_diff_side": "attacker" if first_diff % 2 == 0 else "defender",
                    "base_move": bm[first_diff],
                    "cand_move": cm[first_diff],
                    "base_cook_status": bc,
                    "cand_cook_status": cc,
                    "cook_changed": bc != cc,
                }
            )
    newly_restored_details = [
        {
            "id": pid,
            "shortest_plies": cand_m[pid]["shortest_plies"],
            "cook_status": cand_m[pid]["cook_status"],
            "cook_ply": cand_m[pid]["cook_ply"],
            "cook_move": cand_m[pid]["cook_move"],
            "cook_plies": cand_m[pid]["cook_plies"],
            "moves": " ".join(cand_m[pid]["moves"]),
        }
        for pid in gained_m
    ]

    all_phase0_gates_pass = (
        crit2_pass and crit4_pass and crit5_pass and crit6_pass and crit7_pass
    )
    return {
        "all_phase0_gates_pass": all_phase0_gates_pass,
        "criterion_2": {
            "pass": crit2_pass,
            "contradictions_sum": contradictions_sum,
        },
        "criterion_4_cond_m": {
            "pass": crit4_pass,
            "base_exact_count": len(base_m_exact),
            "cand_exact_count": len(cand_m_exact),
            "mismatches": crit4_mismatches,
        },
        "criterion_5_cond_m": {
            "pass": crit5_pass,
            "base_restored_count": len(base_m_restored),
            "cand_restored_count": len(cand_m_restored),
            "lost": lost_m,
            "gained": gained_m,
        },
        "criterion_6_cond_l": {
            "pass": crit6_pass,
            "all_5_restored": crit6_all_restored,
            "all_under_cap": crit6_all_under_cap,
            "stage3_visits_sum": crit6_s3_total,
            "stage3_visits_cap": CRIT6_TOTAL_CAP,
            "per_problem": crit6_per_problem,
        },
        "criterion_7_cond_t": {
            "pass": crit7_pass,
            "base_restored_count": len(base_t_restored),
            "cand_restored_count": len(cand_t_restored),
            "lost": lost_t,
            "gained": gained_t,
            "long5_restored_ids": long5_t_restored,
            "long5_restored_count": len(long5_t_restored),
            "long5_details": long5_t_details,
        },
        "main_line_and_cook_changes_cond_m": {
            "both_restored_count": len(both_m_restored),
            "same_main_line_count": len(same_line_ids),
            "diff_main_line_count": len(diff_line_details),
            "same_line_cook_mismatches": same_line_cook_mismatches,
            "diff_line_details": diff_line_details,
            "newly_restored_details": newly_restored_details,
        },
    }


def main() -> int:
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("--basic-l", type=Path, required=True)
    ap.add_argument("--ubhint-l", type=Path, required=True)
    ap.add_argument("--base-l", type=Path, default=None)
    ap.add_argument("--base-m", type=Path, default=None)
    ap.add_argument("--cand-m", type=Path, default=None)
    ap.add_argument("--base-t", type=Path, default=None)
    ap.add_argument("--cand-t", type=Path, default=None)
    ap.add_argument("--out-json", type=Path, required=True)
    args = ap.parse_args()

    basic_l = load_records(args.basic_l)
    ub_l = load_records(args.ubhint_l)
    rule1 = compare_rule1(basic_l, ub_l)
    out: dict = {
        "rule1_comparison_cond_l": rule1,
        "probes_basic_cond_l": summarize_probes(basic_l),
        "probes_ubhint_cond_l": summarize_probes(ub_l),
    }

    if all(
        x is not None
        for x in (args.base_l, args.base_m, args.cand_m, args.base_t, args.cand_t)
    ):
        cand_l = ub_l if rule1["adopt_upper_bound_hint"] else basic_l
        base_l = load_records(args.base_l)
        base_m = load_records(args.base_m)
        cand_m = load_records(args.cand_m)
        base_t = load_records(args.base_t)
        cand_t = load_records(args.cand_t)
        out["criteria"] = check_criteria(
            base_l, cand_l, base_m, cand_m, base_t, cand_t
        )
        out["probes_chosen_cond_m"] = summarize_probes(cand_m)
        out["probes_chosen_cond_t"] = summarize_probes(cand_t)

    args.out_json.parent.mkdir(parents=True, exist_ok=True)
    with args.out_json.open("w", encoding="utf-8") as fh:
        json.dump(out, fh, indent=2, ensure_ascii=False)
    print(json.dumps({k: v for k, v in out.items() if not k.startswith("probes_")}, indent=2, ensure_ascii=False))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
