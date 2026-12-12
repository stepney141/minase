#!/usr/bin/env python3
"""フェーズ0の8組比較・3回中央値タイブレーク・再利用比較・閾値試算を集計するスクリプト。"""

from __future__ import annotations

import argparse
import json
import statistics
from pathlib import Path

MODES_ORDER = [
    ("none", "exclude"),
    ("none", "normal"),
    ("remaining_key", "exclude"),
    ("remaining_key", "normal"),
    ("dual_key", "exclude"),
    ("dual_key", "normal"),
    ("lower_bound", "exclude"),
    ("lower_bound", "normal"),
]


def load_run(path: Path) -> dict:
    with path.open("r", encoding="utf-8") as fh:
        return json.load(fh)


def main() -> int:
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("--runs-dir", type=Path, required=True)
    p.add_argument("--tiebreak-dir", type=Path, default=None)
    p.add_argument("--reuse-json", type=Path, default=None)
    p.add_argument("--cond-s-json", type=Path, default=None)
    p.add_argument("--cond-t-json", type=Path, default=None)
    p.add_argument("--cond-x-json", type=Path, default=None)
    args = p.parse_args()

    runs: dict[tuple[str, str], dict] = {}
    exact_plies_seen: dict[str, int] = {}

    print("| TT方式 | R1経路再現 | 工程1確定 | 工程1未決 | 最短確定 | visits合計 | nodes合計 | verifier合計 | 保存省略(cutoff) | 保存省略(rep) | 最短確定時点time合計(s) |")
    print("|---|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|")
    for tt_mode, r1_rep in MODES_ORDER:
        f = args.runs_dir / f"{tt_mode}_{r1_rep}.json"
        if not f.exists():
            continue
        data = load_run(f)
        runs[(tt_mode, r1_rep)] = data
        s = data["summary"]
        for rec in data["records"]:
            if rec["shortest_status"] == "exact":
                pid = rec["id"]
                pl = int(rec["shortest_plies"])
                if pid in exact_plies_seen and exact_plies_seen[pid] != pl:
                    raise RuntimeError(
                        f"CROSS-MODE SHORTEST MISMATCH on {pid}: {exact_plies_seen[pid]} vs {pl} in {tt_mode}_{r1_rep}"
                    )
                exact_plies_seen[pid] = pl
        print(
            f"| `{tt_mode}` | `{r1_rep}` | {s['stage1_solved']} | {s['stage1_unsolved']} | "
            f"{s['shortest_exact_count']} | {s['stage12_visits_total']:,} | {s['nodes_total']:,} | "
            f"{s['verifier_positions_total']:,} | {s['omitted_cutoff_total']:,} | "
            f"{s['omitted_rep_total']:,} | {s['shortest_stage_us_exact_total']/1e6:.3f} |"
        )

    if not runs:
        return 0

    max_exact = max(d["summary"]["shortest_exact_count"] for d in runs.values())
    top_modes = [
        m for m in MODES_ORDER if m in runs and runs[m]["summary"]["shortest_exact_count"] == max_exact
    ]
    print(f"\nRule 1 top count: {max_exact}/37 -> modes: {top_modes}")

    if len(top_modes) > 1:
        common_ids = None
        for m in top_modes:
            ids = {
                r["id"]
                for r in runs[m]["records"]
                if r["shortest_status"] == "exact"
            }
            common_ids = ids if common_ids is None else (common_ids & ids)
        assert common_ids is not None
        common_sorted = sorted(common_ids)
        print(f"Common exact IDs across tied modes ({len(common_sorted)}): {','.join(common_sorted)}")

        for m in top_modes:
            us_sum = sum(
                int(r["shortest_stage_us"])
                for r in runs[m]["records"]
                if r["id"] in common_ids
            )
            print(f"  Initial run common shortest_stage_us ({m[0]}_{m[1]}): {us_sum/1e6:.4f}s")

        if args.tiebreak_dir and args.tiebreak_dir.exists():
            print("\nRule 2 single-core 3-round median on common exact IDs:")
            for m in top_modes:
                round_sums: list[int] = []
                for rnd in (1, 2, 3):
                    tf = args.tiebreak_dir / f"{m[0]}_{m[1]}_r{rnd}.json"
                    if tf.exists():
                        tdata = load_run(tf)
                        us = sum(
                            int(r["shortest_stage_us"])
                            for r in tdata["records"]
                            if r["id"] in common_ids
                        )
                        round_sums.append(us)
                if round_sums:
                    med = statistics.median(round_sums)
                    print(
                        f"  {m[0]}_{m[1]}: rounds={[round(x/1e6, 4) for x in round_sums]}s -> median={med/1e6:.4f}s"
                    )

    if args.reuse_json and args.reuse_json.exists():
        rdata = load_run(args.reuse_json)
        rs = rdata["summary"]
        print(
            f"\nRule 4 with disproof reuse ON: shortest_exact={rs['shortest_exact_count']}/37, "
            f"reuses={rs['reuses_total']:,}, visits={rs['visits_total']:,}, "
            f"shortest_time={rs['shortest_stage_us_exact_total']/1e6:.3f}s"
        )

    for label, pth in [
        ("Cond S (5m shortest)", args.cond_s_json),
        ("Cond T (5m shortest_and_cooks)", args.cond_t_json),
        ("Cond X (5m extra=2, final=true)", args.cond_x_json),
    ]:
        if pth and pth.exists():
            cdata = load_run(pth)
            cs = cdata["summary"]
            s_exact = cs["shortest_exact_count"]
            m_rest = cs["main_line_restored_count"]
            c_dec = cs["cook_conclusion_count"]
            print(
                f"\n{label}: stage1={cs['stage1_solved']}/37, shortest_exact={s_exact}/37 "
                f"(86-prop={(86 * s_exact) // 37}), main_line={m_rest}/37 "
                f"(86-prop={(86 * m_rest) // 37}), cook_decided={c_dec}/37 "
                f"(86-prop={(86 * c_dec) // 37}, counts={cs['cook_counts']})"
            )
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
