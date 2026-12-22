#!/usr/bin/env python3
"""合法手1つの手番割合と、先読み方式ごとの引き継ぎ訪問数(raw.json)を集計してresults.jsonへまとめる。"""

from __future__ import annotations

import argparse
import json
from pathlib import Path

import numpy as np


def bootstrap_ratio(
    sums: np.ndarray,
    counts: np.ndarray,
    replicates: int,
    seed: int,
) -> dict[str, float]:
    n_units = len(sums)
    if n_units == 0 or counts.sum() == 0:
        raise ValueError("empty input for bootstrap_ratio")
    rng = np.random.Generator(np.random.PCG64(seed))
    boot = np.empty(replicates, dtype=np.float64)
    chunk = 1000
    for start in range(0, replicates, chunk):
        size = min(chunk, replicates - start)
        idx = rng.integers(0, n_units, size=(size, n_units))
        boot[start : start + size] = sums[idx].sum(axis=1) / counts[idx].sum(axis=1)
    lo, hi = np.percentile(boot, [2.5, 97.5])
    return {
        "estimate": float(sums.sum() / counts.sum()),
        "se": float(boot.std(ddof=1)),
        "ci_95_low": float(lo),
        "ci_95_high": float(hi),
    }


def hist_quantiles(hist: list[int]) -> dict[str, int]:
    arr = np.array(hist, dtype=np.int64)
    total = int(arr.sum())
    if total == 0:
        return {"min": 0, "p01": 0, "p10": 0, "p50": 0, "p90": 0}
    nz = np.flatnonzero(arr > 0)
    csum = np.cumsum(arr)
    def pct(p: float) -> int:
        target = max(1, int(np.ceil(total * p)))
        return int(np.searchsorted(csum, target))
    return {
        "min": int(nz[0]),
        "p01": pct(0.01),
        "p10": pct(0.10),
        "p50": pct(0.50),
        "p90": pct(0.90),
    }


def summarize_turn_census(tc: dict) -> dict:
    turns = tc["turns"]
    t_ns = tc["total_think_time_ns"]
    out = {
        "turns": turns,
        "legal_1_count": tc["legal_1"],
        "legal_1_fraction": tc["legal_1"] / turns if turns else 0.0,
        "legal_2_count": tc["legal_2"],
        "legal_2_fraction": tc["legal_2"] / turns if turns else 0.0,
        "root_1_count": tc["root_1"],
        "root_1_fraction": tc["root_1"] / turns if turns else 0.0,
        "root_1_via_rep_win": tc["root_1_via_rep_win"],
        "root_1_via_rep_loss_filter": tc["root_1_via_rep_loss_filter"],
        "legal_move_count_quantiles": hist_quantiles(tc["legal_counts_hist"]),
    }
    if t_ns > 0:
        out["total_think_time_sec"] = t_ns / 1e9
        out["legal_1_think_time_fraction"] = tc["legal_1_think_time_ns"] / t_ns
        out["root_1_think_time_fraction"] = tc["root_1_think_time_ns"] / t_ns
    if tc["ponder_eligible_transitions"] > 0:
        el = tc["ponder_eligible_transitions"]
        em = tc["ponder_emitted"]
        ht = tc["ponder_hits"]
        out["recorded_ponder"] = {
            "eligible_transitions": el,
            "emitted": em,
            "emission_rate": em / el,
            "hits": ht,
            "unconditional_hit_rate": ht / el,
            "conditional_hit_rate_given_emitted": ht / em if em else 0.0,
        }
    return out


def quantiles(arr: np.ndarray) -> dict[str, float]:
    a = arr.astype(np.float64)
    q10, q25, q50, q75, q90 = np.percentile(a, [10, 25, 50, 75, 90])
    return {
        "mean": float(a.mean()),
        "nonzero_fraction": float((a > 0).mean()),
        "min": float(a.min()),
        "p10": float(q10),
        "p25": float(q25),
        "p50": float(q50),
        "p75": float(q75),
        "p90": float(q90),
        "max": float(a.max()),
    }


def summarize_ponder_sim(cond: dict, base_seed: int) -> dict:
    trans = cond["transitions"]
    if not trans:
        raise ValueError(f"no transitions in {cond['name']}")

    def summarize_subset(sub: list[dict], seed_offset: int) -> dict:
        c0 = np.array([t["carried_no_ponder"] for t in sub], dtype=np.float64)
        c1 = np.array([t["carried_predicted_ponder"] for t in sub], dtype=np.float64)
        c2 = np.array([t["carried_opponent_ponder"] for t in sub], dtype=np.float64)
        opp_v = np.array([t["opp_tree_actual_edge_visits"] for t in sub], dtype=np.float64)
        opp_r = np.array([t["opp_tree_actual_edge_rank"] for t in sub], dtype=np.float64)
        emitted = sum(1 for t in sub if t["ponder_emitted"])
        hits = sum(1 for t in sub if t["ponder_hit"])

        # ペア番号を単位とした対応のあるブートストラップ
        by_pair: dict[int, list[dict]] = {}
        for t in sub:
            by_pair.setdefault(int(t["pair_number"]), []).append(t)
        pair_keys = sorted(by_pair.keys())
        p_cnt = np.array([len(by_pair[k]) for k in pair_keys], dtype=np.float64)
        p_s0 = np.array([sum(x["carried_no_ponder"] for x in by_pair[k]) for k in pair_keys], dtype=np.float64)
        p_s1 = np.array([sum(x["carried_predicted_ponder"] for x in by_pair[k]) for k in pair_keys], dtype=np.float64)
        p_s2 = np.array([sum(x["carried_opponent_ponder"] for x in by_pair[k]) for k in pair_keys], dtype=np.float64)
        p_hits = np.array([sum(1 for x in by_pair[k] if x["ponder_hit"]) for k in pair_keys], dtype=np.float64)

        b_ponder = float(cond["ponder_simulations"])
        return {
            "transitions": len(sub),
            "pairs": len(pair_keys),
            "ponder_emitted": emitted,
            "ponder_emission_rate": emitted / len(sub),
            "ponder_hits": hits,
            "ponder_hit_rate_bootstrap": bootstrap_ratio(p_hits, p_cnt, 10_000, base_seed + seed_offset),
            "no_ponder_carried": {
                **quantiles(c0),
                "bootstrap_mean": bootstrap_ratio(p_s0, p_cnt, 10_000, base_seed + seed_offset + 1),
            },
            "predicted_ponder_carried": {
                **quantiles(c1),
                "fraction_of_ponder_budget": float(c1.mean() / b_ponder),
                "bootstrap_mean": bootstrap_ratio(p_s1, p_cnt, 10_000, base_seed + seed_offset + 2),
            },
            "opponent_ponder_carried": {
                **quantiles(c2),
                "fraction_of_ponder_budget": float(c2.mean() / b_ponder),
                "bootstrap_mean": bootstrap_ratio(p_s2, p_cnt, 10_000, base_seed + seed_offset + 3),
            },
            "diff_opponent_minus_predicted": bootstrap_ratio(
                p_s2 - p_s1, p_cnt, 10_000, base_seed + seed_offset + 4
            ),
            "diff_predicted_minus_no_ponder": bootstrap_ratio(
                p_s1 - p_s0, p_cnt, 10_000, base_seed + seed_offset + 5
            ),
            "diff_opponent_minus_no_ponder": bootstrap_ratio(
                p_s2 - p_s0, p_cnt, 10_000, base_seed + seed_offset + 6
            ),
            "opponent_tree_actual_move_visits": quantiles(opp_v),
            "opponent_tree_actual_move_rank": {
                "mean": float(opp_r.mean()),
                "p50": float(np.median(opp_r)),
                "p90": float(np.percentile(opp_r, 90)),
                "rank_1_fraction": float((opp_r == 1).mean()),
                "top_3_fraction": float((opp_r <= 3).mean()),
            },
        }

    matched_sub = [t for t in trans if t["best_matched_recorded"]]
    out = {
        "name": cond["name"],
        "rules": cond["rules"],
        "net_sha256": cond["net_sha256"],
        "self_simulations": cond["self_simulations"],
        "ponder_simulations": cond["ponder_simulations"],
        "trajectories": cond["trajectories"],
        "best_move_matched_recorded_fraction": len(matched_sub) / len(trans),
        "all_transitions": summarize_subset(trans, 0),
    }
    if matched_sub:
        out["best_matched_transitions"] = summarize_subset(matched_sub, 100)
    return out


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--raw", type=Path, required=True)
    parser.add_argument("--out", type=Path, required=True)
    args = parser.parse_args()

    raw = json.loads(args.raw.read_text(encoding="utf-8"))

    match_summaries = []
    for md in raw["match_datasets"]:
        match_summaries.append(
            {
                "name": md["name"],
                "rules": md["rules"],
                "total_pairs": md["total_pairs"],
                "valid_pairs": md["valid_pairs"],
                "discarded_pairs": md["discarded_pairs"],
                "valid_games": md["valid_games"],
                "mcts_turns": summarize_turn_census(md["mcts_turns"]),
                "all_turns": summarize_turn_census(md["all_turns"]),
            }
        )

    mnsd_summaries = []
    for nd in raw["mnsd_datasets"]:
        mnsd_summaries.append(
            {
                "name": nd["name"],
                "rules": nd["rules"],
                "games": nd["games"],
                "all_turns": summarize_turn_census(nd["all_turns"]),
            }
        )

    ponder_summaries = []
    for idx, pc in enumerate(raw["ponder_simulations"]):
        ponder_summaries.append(summarize_ponder_sim(pc, 20261250 + idx * 1000))

    result = {
        "forced_move_and_recorded_ponder_census": {
            "match_datasets": match_summaries,
            "mnsd_datasets": mnsd_summaries,
        },
        "ponder_carryover_simulations": ponder_summaries,
    }
    args.out.parent.mkdir(parents=True, exist_ok=True)
    args.out.write_text(json.dumps(result, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")
    print(json.dumps(result, ensure_ascii=False, indent=2))


if __name__ == "__main__":
    main()
