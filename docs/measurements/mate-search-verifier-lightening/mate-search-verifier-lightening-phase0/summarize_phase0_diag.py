#!/usr/bin/env python3
"""フェーズ0の診断出力（measure.py が取り込んだ msdg-diag 行）と perf の集計を候補ごとにまとめる。

使い方:
  python3 -B summarize_phase0_diag.py --base-dir <基準の出力先> --diag-dir <診断の出力先> \
      --perf-json <phase0-perf-summary.json> --out results/phase0-diag-summary.json

診断の出力先には次のタグの出力があることを前提にする。
  diag（条件M）、diag-ns90、diag-ns60（条件NS）、diag-tail1601（条件TAIL）、diag-n60（条件N）、diag-s（条件S）
  c2-<stack|query|shared34|shared234>（条件M）、同 -ns90、同 -tail1601
  c3a-<on|off>-ns4（条件NSの4作品）、c3a-<on|off>-tail1601、c3a-on（条件M）
"""

from __future__ import annotations

import argparse
from collections import Counter, defaultdict
import json
from pathlib import Path

MODES = ("stack", "query", "shared34", "shared234")
SKIP = {"name", "raw", "phase", "claim", "side", "scope"}
MAXIMA = ("max_len", "capacity", "max_entries_current", "max_entries_previous", "max_piece_bytes",
          "max_piece_bytes_current", "max_piece_bytes_previous")


def records(path: Path):
    return json.loads(path.read_text(encoding="utf-8"))["records"]


def stage_visits(record, name):
    hits = [s["visits"] for s in record["stages"] if s["name"] == name]
    return hits[-1] if hits else None


def phases(record):
    """工程ごとの訪問数。到達していない工程は None。"""
    total = record["stats"]["visits"]
    exists, shortest = stage_visits(record, "exists"), stage_visits(record, "shortest")
    main, cooks = stage_visits(record, "main_line"), stage_visits(record, "cooks")
    return {
        "total": total,
        "to_shortest": shortest,
        "phase3": None if shortest is None else (main if main is not None else total) - shortest,
        "phase3_completed": main is not None,
        "phase4_to_cooks_stage": None if main is None or cooks is None else cooks - main,
        "after_main_line": None if main is None else total - main,
        "exists": exists,
    }


def diag_sum(recs, name, **where):
    """同じ name（と工程などの条件）の行を全問題で合算する。最大値の欄は最大を取る。"""
    total = Counter()
    for record in recs:
        for row in record["diag"]:
            if row["name"] != name or any(str(row.get(k)) != v for k, v in where.items()):
                continue
            for key, value in row.items():
                if key in SKIP:
                    continue
                if key in MAXIMA:
                    total[key] = max(total[key], int(value))
                else:
                    total[key] += int(value)
    return dict(total)


def by_phase(recs, name, keys=("phase",)):
    groups = defaultdict(list)
    for record in recs:
        for row in record["diag"]:
            if row["name"] == name:
                groups[tuple(row.get(k) for k in keys)].append(row)
    out = {}
    for group, rows in sorted(groups.items()):
        total = Counter()
        for row in rows:
            for key, value in row.items():
                if key in SKIP:
                    continue
                if key in MAXIMA:
                    total[key] = max(total[key], int(value))
                else:
                    total[key] += int(value)
        out["/".join(f"{k}={v}" for k, v in zip(keys, group))] = dict(total)
    return out


def sum_phases(recs):
    total = Counter()
    for record in recs:
        for key, value in phases(record).items():
            if isinstance(value, bool) or value is None:
                continue
            total[key] += value
    return dict(total)


def ratio(num, den):
    return None if not den else num / den


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--base-dir", type=Path, required=True)
    parser.add_argument("--diag-dir", type=Path, required=True)
    parser.add_argument("--perf-json", type=Path, required=True)
    parser.add_argument("--out", type=Path, required=True)
    args = parser.parse_args()
    d = args.diag_dir
    out = {}

    inputs = {
        "m": records(d / "diag-cond-m.json"),
        "ns90": records(d / "diag-ns90-cond-ns.json"),
        "tail1601": records(d / "diag-tail1601-cond-tail.json"),
        "n60": records(d / "diag-n60-cond-n.json"),
        "ns60": records(d / "diag-ns60-cond-ns.json"),
        "s": records(d / "diag-s-cond-s.json"),
    }
    out["verify_by_phase_and_claim"] = {
        name: by_phase(recs, "verify", ("phase", "claim")) for name, recs in inputs.items()
    }

    # 候補2: 基準の内訳と、試作4変種を実際に動かしたときの訪問数の差。
    cand2 = {}
    files = {"m": "cond-m", "ns90": "ns90-cond-ns", "tail1601": "tail1601-cond-tail"}
    for name, suffix in files.items():
        base = inputs[name]
        entry = {
            "base_phases": sum_phases(base),
            "base_cand2_counters": by_phase(base, "cand2"),
            "base_bounded_disproof": {
                phase: diag_sum(base, "verify", phase=phase, claim="bounded_disproof")
                for phase in ("2", "3", "4")
            },
            "modes": {},
        }
        base_total = entry["base_phases"]["total"]
        base_p34 = sum(
            entry["base_bounded_disproof"][p].get("visits", 0) for p in ("3", "4"))
        eligible = sum(v.get("eligible_visits", 0) for v in entry["base_cand2_counters"].values())
        entry["phase34_bounded_disproof_visits"] = base_p34
        entry["phase34_eligible_visits"] = eligible
        entry["eligible_share_of_phase34_bounded_disproof"] = ratio(eligible, base_p34)
        for mode in MODES:
            path = d / f"c2-{mode}-{suffix}.json"
            if not path.exists():
                continue
            recs = records(path)
            ph = sum_phases(recs)
            base_by_id = {r["id"]: r for r in base}
            entry["modes"][mode] = {
                "phases": ph,
                "saved_total_visits": base_total - ph["total"],
                "saved_share_of_base_total": ratio(base_total - ph["total"], base_total),
                "phase2_identical": all(
                    [(s["name"], s["plies"], s["visits"]) for s in r["stages"]
                     if s["name"] in ("exists", "upper", "shortest")]
                    == [(s["name"], s["plies"], s["visits"])
                        for s in base_by_id[r["id"]]["stages"]
                        if s["name"] in ("exists", "upper", "shortest")]
                    for r in recs),
                "lower_bound": by_phase(recs, "lower_bound"),
                "verified": Counter(r["stats"]["verified"] for r in recs),
                "reasons": Counter(r["stats"]["reason"] for r in recs),
            }
        modes = entry["modes"]
        if all(m in modes for m in MODES):
            saved = {m: modes[m]["saved_total_visits"] for m in MODES}
            entry["saved_breakdown"] = {
                "stack_returns_only": saved["stack"],
                "same_query_table": saved["query"] - saved["stack"],
                "earlier_queries": saved["shared34"] - saved["query"],
                "phase2_carryover": saved["shared234"] - saved["shared34"],
                "carryover_share_of_phase34_visits": ratio(
                    saved["shared234"] - saved["query"],
                    base_total - entry["base_phases"]["to_shortest"]),
            }
        cand2[name] = entry
    out["cand2"] = cand2

    # 候補3aと3b: 試作を有効にした実行と無効の実行の工程3の差。
    cand3 = {}
    for name, suffix in (("ns4", "ns4-cond-ns"), ("tail1601", "tail1601-cond-tail")):
        on = {r["id"]: r for r in records(d / f"c3a-on-{suffix}.json")}
        off = {r["id"]: r for r in records(d / f"c3a-off-{suffix}.json")}
        for pid in off:
            def restore(record):
                return next(row for row in record["diag"]
                            if row["name"] == "restore" and row["scope"] == "main")
            p_on, p_off = phases(on[pid]), phases(off[pid])
            r_on, r_off = restore(on[pid]), restore(off[pid])
            cand3[pid] = {
                "phase2_visits_equal": p_on["to_shortest"] == p_off["to_shortest"],
                "phase3_visits_off": p_off["phase3"],
                "phase3_visits_on": p_on["phase3"],
                "phase3_completed_off": p_off["phase3_completed"],
                "phase3_completed_on": p_on["phase3_completed"],
                "net_saved_share": ratio(p_off["phase3"] - p_on["phase3"], p_off["phase3"]),
                "restored_plies_off": int(r_off["restored_plies"]),
                "restored_plies_on": int(r_on["restored_plies"]),
                "off": {k: int(v) for k, v in r_off.items() if k not in SKIP},
                "on": {k: int(v) for k, v in r_on.items() if k not in SKIP},
                # 候補3bが追加で省けるのは、候補3aの下でなお残る攻め方照会の訪問だけである。
                "cand3b_additional_upper_bound_share": ratio(
                    int(r_on["attacker_query_visits"]), p_off["phase3"]),
            }
    m_on = records(d / "c3a-on-cond-m.json")
    cand3["m"] = {
        "base_phases": sum_phases(inputs["m"]),
        "on_phases": sum_phases(m_on),
        "restore_main_on": diag_sum(m_on, "restore", scope="main"),
        "restore_cook_on": diag_sum(m_on, "restore", scope="cook"),
    }
    out["cand3"] = cand3

    # 候補5: 記録表の登録の内訳。
    out["cand5"] = {
        name: {
            "reuse_phase1": diag_sum(inputs[name], "reuse", phase="1"),
            "seed": diag_sum(inputs[name], "seed"),
            "verify_phase1": by_phase(inputs[name], "verify", ("phase", "claim")),
            "stats": inputs[name][0]["stats"],
        }
        for name in ("n60", "ns60")
    }

    perf = {row["case"]: row for row in json.loads(args.perf_json.read_text(encoding="utf-8"))}

    def share(case, key):
        row = perf[case]
        return ratio(row[key], row["normalized"])

    # 候補1a: 省略できる照会の割合と Advice::lookup の時間比率。
    c1 = diag_sum(inputs["m"], "cand1a")
    out["cand1a"] = {
        "m_counters": c1,
        "m_by_phase": by_phase(inputs["m"], "cand1a"),
        "skippable_share": ratio(c1["skippable"], c1["lookups"]),
        "tag_collisions": c1["skippable_disproof"],
        "classic5_advice_lookup_time_share": share("classic5_total", "advice_lookup"),
        "m_advice_lookup_time_share": share("m_total", "advice_lookup"),
        "classic5_known_sort_time_share_on_base": share("classic5_total", "known_sort"),
    }

    # 候補4aと4b: 省略できる王手判定の比 r と時間比率 t。
    perf_case = {"s": "s_matenro_any", "m": "m_total", "ns90": "ns_tumechu90",
                 "tail1601": "tail_matenro_tail1601", "n60": "n_tumechu60"}
    c4a, c4b = {}, {}
    for name, case in perf_case.items():
        recs = inputs[name]
        proof = diag_sum(recs, "cand4a", side="proof")
        disproof = diag_sum(recs, "cand4a", side="disproof")
        calls = proof.get("gives_check_calls", 0) + disproof.get("gives_check_calls", 0)
        r = ratio(proof.get("capture_frame_gives_check_calls", 0), calls)
        t = share(case, "tree_frame_gives_check")
        c4a[name] = {
            "proof_attacker_frames": proof.get("attacker_frames", 0),
            "capture_frames": proof.get("capture_frames", 0),
            "gives_check_calls_all_attacker_frames": calls,
            "skippable_gives_check_calls": proof.get("capture_frame_gives_check_calls", 0),
            "r": r, "t": t, "t_times_r": None if r is None or t is None else r * t,
        }
        packed = diag_sum(recs, "cand4b")
        c4b[name] = {
            **packed,
            "packed_time_share": share(case, "packed"),
            "frame_drop_time_share": share(case, "frame_drop"),
        }
    out["cand4a"], out["cand4b"] = c4a, c4b
    out["lower_bound_base"] = {name: diag_sum(recs, "lower_bound") for name, recs in inputs.items()}

    args.out.write_text(json.dumps(out, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")
    print(json.dumps(out, ensure_ascii=False, indent=1))


if __name__ == "__main__":
    main()
