#!/usr/bin/env python3
"""フェーズ0の発動診断と追加計測項目を集計し、設計書の見送り基準を判定する。"""

from __future__ import annotations

import argparse
from collections import Counter, defaultdict
import json
from pathlib import Path


def load_records(path: Path):
    return json.loads(path.read_text(encoding="utf-8"))["records"]


def diag_by_kind(record):
    out = defaultdict(list)
    for row in record.get("diag", []):
        out[row["kind"]].append(row)
    return out


def pct(num: int, den: int) -> str:
    return f"{100.0 * num / den:.4f}%" if den else "0.0000%"


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--base-dir", type=Path, required=True)
    parser.add_argument("--diag-dir", type=Path, required=True)
    parser.add_argument("--perf-json", type=Path, required=True)
    parser.add_argument("--out", type=Path, required=True)
    args = parser.parse_args()

    cond_m = load_records(args.diag_dir / "diag-cond-m.json")
    cond_ns = load_records(args.diag_dir / "diag-cond-ns.json")
    cond_tail = load_records(args.diag_dir / "diag-cond-tail.json")
    reuse32x_ns = load_records(args.diag_dir / "reuse32x-cond-ns.json")
    all_diag = [("M", r) for r in cond_m] + [("NS", r) for r in cond_ns] + [("TAIL", r) for r in cond_tail]

    total_visits = sum(r["stats"]["visits"] for _, r in all_diag)
    total_expanded = sum(r["stats"]["nodes"] for _, r in all_diag)
    total_verifier_pos = sum(r["stats"]["verifier_positions"] for _, r in all_diag)

    # 1a / 1b: feature buckets across M + NS + TAIL
    feat_counts: dict[str, dict[str, list[int]]] = defaultdict(lambda: defaultdict(lambda: [0, 0]))
    for _, r in all_diag:
        for row in diag_by_kind(r)["feat"]:
            pair = feat_counts[row["item"]][str(row["bucket"])]
            pair[0] += int(row["children"])
            pair[1] += int(row["witnesses"])

    feat_summary = {}
    max_ratio_1ab = 0.0
    for item, buckets in sorted(feat_counts.items()):
        item_total = sum(v[0] for v in buckets.values())
        major = {
            b: {"children": c, "witnesses": w, "share": c / item_total, "win_rate": (w / c if c else 0.0)}
            for b, (c, w) in sorted(buckets.items())
            if item_total > 0 and c * 100 >= item_total
        }
        eligible = len(major) >= 2
        ratio = None
        if eligible:
            rates = [v["win_rate"] for v in major.values()]
            min_r, max_r = min(rates), max(rates)
            ratio = float("inf") if (min_r == 0.0 and max_r > 0.0) else (max_r / min_r if min_r > 0 else 1.0)
            max_ratio_1ab = max(max_ratio_1ab, ratio)
        feat_summary[item] = {
            "total_children": item_total,
            "eligible": eligible,
            "max_over_min_ratio": ratio,
            "major_buckets_ge_1pct": major,
            "all_buckets": {
                b: {"children": c, "witnesses": w, "share": (c / item_total if item_total else 0.0),
                    "win_rate": (w / c if c else 0.0)}
                for b, (c, w) in sorted(buckets.items())
            },
        }
    pass_1ab = max_ratio_1ab >= 1.5

    # Summed counters across M + NS + TAIL
    groups = Counter()
    mate1_saved = 0
    snda = Counter()
    ghi = Counter()
    work_ev = Counter()
    max_proof_h = 0
    max_disproof_h = 0
    proof_gt_u16 = 0
    disproof_gt_u16 = 0
    lower_peaks = []

    for cond_name, r in all_diag:
        dk = diag_by_kind(r)
        for row in dk["groups"]:
            for k in ("promo_pair_at_expand", "promo_pair_active_step", "promo_pair_excl_2b",
                      "interpose_at_expand", "interpose_active_step", "defender_expanded_nodes"):
                groups[k] += int(row[k])
        for row in dk["mate1"]:
            mate1_saved += int(row["mate1_saved_expansions"])
        for row in dk["snda"]:
            snda["unresolved"] += int(row["snda_confluence_unresolved"])
            snda["covered_m2"] += int(row["snda_covered_by_method2"])
        for row in dk["ghi"]:
            ghi["nodes"] += int(row["ghi_rep_dependent_reexpanded_nodes"])
            ghi["roots"] += int(row["ghi_reexpand_roots"])
            ghi["all_gen"] += int(row["ghi_all_gen_reexpanded"])
        for row in dk["work_eviction"]:
            for k in ("work_evicted_multi", "work_evicted_by_work",
                      "work_evicted_multi_reexpanded", "work_evicted_by_work_reexpanded"):
                work_ev[k] += int(row[k])
        for row in dk["tt_height"]:
            max_proof_h = max(max_proof_h, int(row["max_proof_height"]))
            max_disproof_h = max(max_disproof_h, int(row["max_disproof_height"]))
            proof_gt_u16 += int(row["proof_gt_u16"])
            disproof_gt_u16 += int(row["disproof_gt_u16"])
        for row in dk["lower"]:
            if int(row["inserts"]) > 0 or int(row["record_rotations"]) > 0 or int(row["piece_rotations"]) > 0:
                lower_peaks.append({
                    "cond": cond_name,
                    "id": r["id"],
                    **{k: int(row[k]) for k in (
                        "peak_face0_records", "peak_face0_pieces", "peak_total_records",
                        "peak_total_pieces", "max_records_per_face", "max_pieces_per_face",
                        "record_rotations", "piece_rotations", "inserts", "updates",
                        "skipped_root", "skipped_unrecordable", "skipped_returns_above"
                    )}
                })

    pass_2a_3a = groups["promo_pair_at_expand"] * 100 >= total_expanded
    pass_2b_3b = (
        groups["defender_expanded_nodes"] > 0
        and groups["interpose_at_expand"] * 100 >= groups["defender_expanded_nodes"]
    )
    pass_5a = mate1_saved * 100 >= total_expanded

    # Candidate 4 from perf
    perf_rows = {row["case"]: row for row in json.loads(args.perf_json.read_text(encoding="utf-8"))}
    c4_matenro = perf_rows["matenro_any"]["dfpn_attacker_movegen_or_check"] / perf_rows["matenro_any"]["normalized"]
    c4_classic5 = perf_rows["classic5_total"]["dfpn_attacker_movegen_or_check"] / perf_rows["classic5_total"]["normalized"]
    pass_4 = c4_matenro >= 0.05 or c4_classic5 >= 0.05

    # Candidate 6a, 6b
    assert len(reuse32x_ns) == 1 and reuse32x_ns[0]["id"] == "tumechu60"
    r32 = reuse32x_ns[0]
    t60_32x_verified = r32["stats"].get("verified") == "mate"
    t60_diag = next(r for r in cond_ns if r["id"] == "tumechu60")
    t60_dk = diag_by_kind(t60_diag)
    t60_reuse = t60_dk["reuse"][0]
    t60_stages = {row["stage"]: row for row in t60_dk["stage"]}
    t60_ver_visits = sum(int(row["verifier_visits"]) for row in t60_stages.values())
    t60_ver_pos = int(t60_diag["stats"]["verifier_positions"])
    # Also sum across all M + NS + TAIL
    all_reuse = Counter()
    all_ver_visits = 0
    for _, r in all_diag:
        dk = diag_by_kind(r)
        for row in dk["reuse"]:
            for k in ("reuse_revisit_entries", "reuse_revisit_verifier_below",
                      "reuse_revisit_eligible_verifier_below", "reuse_revisit_total_below",
                      "reuse_revisit_verifier_including_entry", "reuse_revisit_total_including_entry"):
                all_reuse[k] += int(row[k])
        for row in dk["stage"]:
            all_ver_visits += int(row["verifier_visits"])
    pass_6ab = (
        t60_32x_verified
        or int(t60_reuse["reuse_revisit_verifier_below"]) * 100 >= t60_ver_pos
        or int(t60_reuse["reuse_revisit_total_below"]) * 100 >= t60_ver_visits
    )

    # tumechu12 research reasons (Phase 0 required breakdown)
    t12_diag = next(r for r in cond_ns if r["id"] == "tumechu12")
    t12_research = diag_by_kind(t12_diag)["research_reasons"]

    # Candidate 8 (SNDA)
    snda_rate_ok = snda["unresolved"] * 100 >= total_expanded
    snda_not_covered = snda["unresolved"] > 0 and snda["covered_m2"] * 10 < snda["unresolved"] * 8
    pass_8 = snda_rate_ok and snda_not_covered

    # Candidate 9a (TCA)
    tca_unsolved = []
    tca_all = []
    pass_9a = False
    for cond_name, r in all_diag:
        tca_row = diag_by_kind(r)["tca"][0]
        vis = int(r["stats"]["visits"])
        exp = int(tca_row["expanded_nodes"])
        dist = int(tca_row["distinct_expanded_keys"])
        rev = int(tca_row["tca_same_threshold_revisits"])
        ratio_exp = (exp / dist) if dist > 0 else 0.0
        unsolved_shortest = r["shortest"] is None or r["shortest"].get("status") != "exact"
        entry = {
            "cond": cond_name,
            "id": r["id"],
            "unsolved_shortest": unsolved_shortest,
            "visits": vis,
            "same_threshold_revisits": rev,
            "revisit_pct_visits": (100.0 * rev / vis if vis else 0.0),
            "expanded_nodes": exp,
            "distinct_expanded_keys": dist,
            "expanded_per_distinct": ratio_exp,
        }
        tca_all.append(entry)
        if unsolved_shortest:
            tca_unsolved.append(entry)
            if rev * 200 >= vis or exp >= 5 * dist:
                pass_9a = True

    # Candidate 9b (base/twin GHI)
    ghi_strict_below = ghi["nodes"] - ghi["roots"]
    pass_9b = ghi_strict_below * 100 >= total_expanded * 5
    pass_9b_inclusive = ghi["nodes"] * 100 >= total_expanded * 5

    # Candidate 10a (M only)
    m_bm = Counter()
    for r in cond_m:
        for row in diag_by_kind(r)["best_move"]:
            for k in ("verifier_advice_lookups", "verifier_candidate_tt_lookups",
                      "disproof_line_lookups", "disproof_line_tt_lookups",
                      "verifier_total_tt_lookups", "best_move_other_lookups", "best_move_all_lookups"):
                m_bm[k] += int(row[k])
    pass_10a = (
        m_bm["verifier_candidate_tt_lookups"] > 0
        and m_bm["best_move_other_lookups"] * 100 >= m_bm["verifier_candidate_tt_lookups"] * 25
    )
    pass_10a_total_tt = (
        m_bm["verifier_total_tt_lookups"] > 0
        and m_bm["best_move_other_lookups"] * 100 >= m_bm["verifier_total_tt_lookups"] * 25
    )

    # Candidate 10b
    pass_10b = work_ev["work_evicted_multi_reexpanded"] * 100 >= total_expanded * 2

    # Candidate 10c across all 15 baseline conditions
    c10c_triggers = []
    c10c_max = (0.0, None, None, 0, 0)
    for json_file in sorted(args.base_dir.glob("base-cond-*.json")):
        payload = json.loads(json_file.read_text(encoding="utf-8"))
        cname = payload["cond"]
        for r in payload["records"]:
            vis = int(r["stats"].get("visits", 0))
            sf = int(r["stats"].get("store_failures", 0))
            if vis > 0:
                rate = sf / vis
                if rate > c10c_max[0]:
                    c10c_max = (rate, cname, r["id"], sf, vis)
                if sf * 1000 >= vis:
                    c10c_triggers.append({
                        "cond": cname, "id": r["id"], "hash_mib": r["hash_mib"],
                        "store_failures": sf, "visits": vis, "pct": 100.0 * rate,
                    })
    pass_10c = len(c10c_triggers) > 0

    report = {
        "totals_m_ns_tail": {
            "visits": total_visits,
            "expanded_nodes": total_expanded,
            "verifier_positions": total_verifier_pos,
            "verifier_visits_with_research": all_ver_visits,
        },
        "decisions": {
            "1a": pass_1ab,
            "1b": pass_1ab,
            "1c": True,  # no diagnostic gate
            "2a": pass_2a_3a,
            "3a": pass_2a_3a,
            "2b": pass_2b_3b,
            "3b": pass_2b_3b,
            "4": pass_4,
            "5a": pass_5a,
            "6a": pass_6ab,
            "6b": pass_6ab,
            "7": True,   # no diagnostic gate
            "8": pass_8,
            "9a": pass_9a,
            "9b": pass_9b,
            "10a": pass_10a,
            "10b": pass_10b,
            "10c": pass_10c,
        },
        "details": {
            "1a_1b": {"max_ratio": max_ratio_1ab, "items": feat_summary},
            "2a_3a": {
                "promo_pair_at_expand": groups["promo_pair_at_expand"],
                "promo_pair_excl_2b": groups["promo_pair_excl_2b"],
                "promo_pair_active_step": groups["promo_pair_active_step"],
                "expanded_nodes": total_expanded,
                "pct_at_expand": pct(groups["promo_pair_at_expand"], total_expanded),
                "pct_excl_2b": pct(groups["promo_pair_excl_2b"], total_expanded),
            },
            "2b_3b": {
                "interpose_at_expand": groups["interpose_at_expand"],
                "interpose_active_step": groups["interpose_active_step"],
                "defender_expanded_nodes": groups["defender_expanded_nodes"],
                "pct_at_expand": pct(groups["interpose_at_expand"], groups["defender_expanded_nodes"]),
            },
            "4": {
                "matenro_any_pct": f"{100*c4_matenro:.2f}%",
                "classic5_total_pct": f"{100*c4_classic5:.2f}%",
            },
            "5a": {
                "mate1_saved_expansions": mate1_saved,
                "expanded_nodes": total_expanded,
                "pct": pct(mate1_saved, total_expanded),
            },
            "6a_6b": {
                "tumechu60_32x_verified": t60_32x_verified,
                "tumechu60_32x_stats": r32["stats"],
                "tumechu60_reuse": t60_reuse,
                "tumechu60_verifier_positions": t60_ver_pos,
                "tumechu60_verifier_visits": t60_ver_visits,
                "tumechu60_below_pct_verifier_pos": pct(int(t60_reuse["reuse_revisit_verifier_below"]), t60_ver_pos),
                "tumechu60_eligible_below_pct_verifier_pos": pct(int(t60_reuse["reuse_revisit_eligible_verifier_below"]), t60_ver_pos),
                "tumechu60_total_below_pct_verifier_visits": pct(int(t60_reuse["reuse_revisit_total_below"]), t60_ver_visits),
                "all_m_ns_tail_reuse": dict(all_reuse),
            },
            "8": {
                "snda_confluence_unresolved": snda["unresolved"],
                "snda_covered_by_method2": snda["covered_m2"],
                "expanded_nodes": total_expanded,
                "pct_expanded": pct(snda["unresolved"], total_expanded),
                "pct_covered_by_m2": pct(snda["covered_m2"], snda["unresolved"]),
            },
            "9a": {
                "unsolved_shortest_problems": tca_unsolved,
            },
            "9b": {
                "ghi_strict_below": ghi_strict_below,
                "ghi_including_roots": ghi["nodes"],
                "ghi_roots": ghi["roots"],
                "ghi_all_gen_including_roots": ghi["all_gen"],
                "expanded_nodes": total_expanded,
                "pct_strict_below": pct(ghi_strict_below, total_expanded),
                "pct_including_roots": pct(ghi["nodes"], total_expanded),
                "pass_if_inclusive": pass_9b_inclusive,
            },
            "10a": {
                **dict(m_bm),
                "pct_of_candidate_tt_lookups": pct(m_bm["best_move_other_lookups"], m_bm["verifier_candidate_tt_lookups"]),
                "pct_of_total_tt_lookups": pct(m_bm["best_move_other_lookups"], m_bm["verifier_total_tt_lookups"]),
                "pass_against_total_tt": pass_10a_total_tt,
            },
            "10b": {
                **dict(work_ev),
                "expanded_nodes": total_expanded,
                "pct_multi_reexpanded": pct(work_ev["work_evicted_multi_reexpanded"], total_expanded),
                "pct_by_work_reexpanded": pct(work_ev["work_evicted_by_work_reexpanded"], total_expanded),
            },
            "10c": {
                "max_rate_pct": 100.0 * c10c_max[0],
                "max_problem": {"cond": c10c_max[1], "id": c10c_max[2], "store_failures": c10c_max[3], "visits": c10c_max[4]},
                "triggers_ge_0_1pct": c10c_triggers,
            },
            "phase0_extra": {
                "tt_max_proof_height": max_proof_h,
                "tt_max_disproof_height": max_disproof_h,
                "tt_proof_gt_u16": proof_gt_u16,
                "tt_disproof_gt_u16": disproof_gt_u16,
                "lower_bound_active_runs": lower_peaks,
                "tumechu12_research_reasons": t12_research,
                "tumechu12_researches_stat": t12_diag["stats"]["researches"],
            },
        },
    }

    args.out.write_text(json.dumps(report, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")
    print("=== Phase 0 Activation Diagnostic Summary ===")
    for k, v in report["decisions"].items():
        print(f"  Candidate {k:3s}: {'PASS (implement)' if v else 'SKIP (diagnostic gate)'}")


if __name__ == "__main__":
    main()
