#!/usr/bin/env python3
"""候補ごとの単独測定結果（C2, M, NS, TAIL, TAILH 等）と余詰段階の増減を集計する。"""

from __future__ import annotations

import argparse
import json
from pathlib import Path


def stage_stats(record: dict) -> tuple[int, int, int, int]:
    """(shortest_visits, main_line_visits, cook_only_visits, cook_only_us) を返す。"""
    visits = int(record["stats"]["visits"])
    total_us = int(record["stats"]["total_us"])
    stages = {s["name"]: s for s in record.get("stages", [])}
    s_vis = int(stages["shortest"]["visits"]) if "shortest" in stages else visits
    l_vis = int(stages["main_line"]["visits"]) if "main_line" in stages else visits
    l_us = int(stages["main_line"]["time_us"]) if "main_line" in stages else total_us
    c_vis = int(stages["cooks"]["visits"]) - l_vis if "cooks" in stages and "main_line" in stages else visits - l_vis
    c_us = int(stages["cooks"]["time_us"]) - l_us if "cooks" in stages and "main_line" in stages else total_us - l_us
    return s_vis, l_vis, c_vis, c_us


def summarize_m(records: list[dict]) -> dict:
    s_sum = l_sum = c_vis_sum = c_us_sum = tot_vis = tot_us = 0
    exact_cnt = line_cnt = cook_cnt = 0
    for r in records:
        sv, lv, cv, cu = stage_stats(r)
        s_sum += sv
        l_sum += lv
        c_vis_sum += cv
        c_us_sum += cu
        tot_vis += int(r["stats"]["visits"])
        tot_us += int(r["stats"]["total_us"])
        if r.get("shortest", {}).get("status") == "exact":
            exact_cnt += 1
        if r.get("shortest", {}).get("line") == "restored":
            line_cnt += 1
        if r.get("cook", {}).get("status") in ("found", "none"):
            cook_cnt += 1
    return {
        "total_visits": tot_vis,
        "total_sec": round(tot_us / 1e6, 2),
        "shortest_visits": s_sum,
        "main_line_visits": l_sum,
        "cook_only_visits": c_vis_sum,
        "cook_only_sec": round(c_us_sum / 1e6, 2),
        "exact": exact_cnt,
        "line": line_cnt,
        "cook": cook_cnt,
    }


def main() -> None:
    ap = argparse.ArgumentParser()
    ap.add_argument("--base-dir", type=Path, required=True)
    ap.add_argument("--cand-dir", type=Path, required=True)
    ap.add_argument("--out", type=Path, required=True)
    args = ap.parse_args()

    base_m = summarize_m(json.loads((args.base_dir / "base-cond-m.json").read_text())["records"])
    cands = [
        "cand6a", "cand10a", "cand4",
        "cand1a", "cand1b", "cand1ca", "cand1cb",
        "cand2a", "cand2b", "cand3a", "cand3b", "cand5a",
        "cand7", "cand10c", "cand9a", "cand8", "cand89a", "cand9b", "ctrl7h32",
    ]
    summary = {"base": {"M": base_m}, "candidates": {}}
    for c in cands:
        p_m = args.cand_dir / f"{c}-cond-m.json"
        if not p_m.exists():
            continue
        cm = summarize_m(json.loads(p_m.read_text())["records"])
        cm["shortest_pct"] = round(100.0 * cm["shortest_visits"] / base_m["shortest_visits"], 2)
        cm["main_line_pct"] = round(100.0 * cm["main_line_visits"] / base_m["main_line_visits"], 2)
        cm["cook_only_visits_delta"] = cm["cook_only_visits"] - base_m["cook_only_visits"]
        cm["cook_only_sec_delta"] = round(cm["cook_only_sec"] - base_m["cook_only_sec"], 2)
        summary["candidates"][c] = {"M": cm}

    args.out.parent.mkdir(parents=True, exist_ok=True)
    args.out.write_text(json.dumps(summary, indent=2, ensure_ascii=False) + "\n", encoding="utf-8")
    for c, info in summary["candidates"].items():
        m = info["M"]
        print(
            f"{c:9s} | S={m['shortest_visits']:10d} ({m['shortest_pct']:6.2f}%) | "
            f"L={m['main_line_visits']:10d} ({m['main_line_pct']:6.2f}%) | "
            f"cook_vis_d={m['cook_only_visits_delta']:+11d} | cook_sec_d={m['cook_only_sec_delta']:+8.2f}s | "
            f"stages={m['exact']}/{m['line']}/{m['cook']}"
        )


if __name__ == "__main__":
    main()
