#!/usr/bin/env python3
"""比較元と候補の全条件の出力を突き合わせ、設計書の採否指標を1候補1行のJSONにまとめる。

使い方:
  python3 -B summarize_candidates.py <出力先> <比較元のタグ>:<候補のタグ>... --out results/summary.json
  [--alt <候補のタグ>=<条件>:<alternate.pyのJSON>]...

出力先には <タグ>-cond-<条件>.json がそろっていること（条件MSは欠けていてもよく、欠けた条件は missing に出す）。
"""

from __future__ import annotations

import argparse
import json
from pathlib import Path

VISIT_CONDS = ("v", "n", "a", "c", "c2", "l", "m", "ns", "tail", "tailh")
TIME_CONDS = ("s", "b", "d", "t", "ms")
PHASE2_CONDS = ("m", "l", "c2", "ns", "tail", "tailh")
NS4 = ("tumechu10", "tumechu30", "tumechu70", "tumechu90")


def load(out: Path, tag: str, cond: str):
    path = out / f"{tag}-cond-{cond}.json"
    if not path.exists():
        return None
    return {(r["id"], r.get("hash_mib")): r for r in json.loads(path.read_text())["records"]}


def stage(r):
    s, sh, ck = r["stats"], r.get("shortest") or {}, r.get("cook") or {}
    return dict(
        verified=s["verified"] if s["verified"] in ("mate", "nomate") else None,
        exact=sh.get("plies") if sh.get("status") == "exact" else None,
        line=(sh.get("line") == "restored") or None,
        cook=ck.get("status") if ck.get("status") in ("none", "found") else None,
    )


def stage_visits(r, name):
    hits = [s["visits"] for s in r["stages"] if s["name"] == name]
    return hits[-1] if hits else None


def phase2(r):
    return [(s["name"], s["plies"], s["visits"]) for s in r["stages"]
            if s["name"] in ("exists", "upper", "shortest")]


def identical(b, x):
    return (b["stats"]["visits"] == x["stats"]["visits"] and b["stats"]["nodes"] == x["stats"]["nodes"]
            and b["stats"]["verifier_positions"] == x["stats"]["verifier_positions"]
            and b["moves"] == x["moves"] and b["stats"]["verified"] == x["stats"]["verified"])


def compare(out: Path, base: str, cand: str):
    row = {"base": base, "candidate": cand, "conditions": {}, "missing": []}
    phase2_same = True
    for cond in (*VISIT_CONDS, *TIME_CONDS):
        b, x = load(out, base, cond), load(out, cand, cond)
        if b is None or x is None:
            row["missing"].append(cond)
            continue
        lost, gain, conflict = [], [], []
        for key in b:
            sb, sx = stage(b[key]), stage(x[key])
            for field in ("verified", "exact", "line", "cook"):
                if sb[field] is not None and sx[field] is None:
                    lost.append([key[0], field])
                if sb[field] is None and sx[field] is not None:
                    gain.append([key[0], field])
            for field in ("verified", "exact"):
                if None not in (sb[field], sx[field]) and sb[field] != sx[field]:
                    conflict.append([key[0], field])
            if (sb["cook"] and sx["cook"] and sb["cook"] != sx["cook"]
                    and b[key]["moves"] == x[key]["moves"]):
                conflict.append([key[0], "cook"])
        bad = sum(1 for r in x.values() if r.get("error") or r["stats"]["contradictions"])
        row["conditions"][cond] = {
            "problems": len(b),
            "identical": sum(identical(b[k], x[k]) for k in b),
            "lost": lost, "gain": gain, "conflict": conflict, "bad": bad,
            "visits_base": sum(r["stats"]["visits"] for r in b.values()),
            "visits_candidate": sum(r["stats"]["visits"] for r in x.values()),
        }
        if cond in PHASE2_CONDS:
            phase2_same &= all(phase2(b[k]) == phase2(x[k]) for k in b)
        if cond == "m":
            def total(records, name):
                return sum(stage_visits(r, name) for r in records.values())
            row["m"] = {
                "to_shortest_base": total(b, "shortest"), "to_shortest_candidate": total(x, "shortest"),
                "to_main_line_base": total(b, "main_line"), "to_main_line_candidate": total(x, "main_line"),
                "total_base": row["conditions"]["m"]["visits_base"],
                "total_candidate": row["conditions"]["m"]["visits_candidate"],
            }
            m = row["m"]
            m["main_line_ratio"] = m["to_main_line_candidate"] / m["to_main_line_base"]
            m["total_ratio"] = m["total_candidate"] / m["total_base"]
        if cond == "ns":
            def restore(records):
                return sum(stage_visits(records[(pid, 1024)], "main_line")
                           - stage_visits(records[(pid, 1024)], "shortest") for pid in NS4)
            row["ns4_restore"] = {"base": restore(b), "candidate": restore(x)}
            row["ns4_restore"]["ratio"] = row["ns4_restore"]["candidate"] / row["ns4_restore"]["base"]
        if cond == "ms":
            (rb,), (rx,) = b.values(), x.values()
            row["ms"] = {"base_upper": len(rb["moves"]), "candidate_upper": len(rx["moves"]),
                         "base_visits": rb["stats"]["visits"], "candidate_visits": rx["stats"]["visits"]}
    row["phase2_identical"] = phase2_same
    row["all_visit_conditions_identical"] = all(
        row["conditions"][c]["identical"] == row["conditions"][c]["problems"]
        for c in VISIT_CONDS if c in row["conditions"])
    row["any_lost_conflict_or_bad"] = any(
        v["lost"] or v["conflict"] or v["bad"] for v in row["conditions"].values())
    return row


def alternation(path: Path):
    data = json.loads(path.read_text())
    out = {"from": data["start"], "to": data["end"], "core": data["core"]}
    for side in ("base", "candidate"):
        rounds = data["rounds"][side]
        out[side] = {
            "elapsed_s": [r["elapsed_us"] / 1e6 for r in rounds],
            "max_rss_kib": [r["max_rss_kib"] for r in rounds],
        }
    summary = data["summary"]
    base, cand = summary["base"], summary["candidate"]
    spread_s = (base["elapsed_us"]["max"] - base["elapsed_us"]["min"]) / 1e6
    spread_rss = base["max_rss_kib"]["max"] - base["max_rss_kib"]["min"]
    out.update(
        base_median_s=base["elapsed_us"]["median"] / 1e6,
        candidate_median_s=cand["elapsed_us"]["median"] / 1e6,
        improvement_s=(base["elapsed_us"]["median"] - cand["elapsed_us"]["median"]) / 1e6,
        base_spread_s=spread_s,
        base_median_rss_kib=base["max_rss_kib"]["median"],
        candidate_median_rss_kib=cand["max_rss_kib"]["median"],
        rss_increase_kib=cand["max_rss_kib"]["median"] - base["max_rss_kib"]["median"],
        base_spread_rss_kib=spread_rss,
        # 設計書の許容上限: 比較元の幅と2,048 KiBの大きい方（下界表を共有する版はさらに H/8 を足す）。
        rss_allowance_kib=max(spread_rss, 2048),
    )
    out["faster_than_spread"] = out["improvement_s"] > spread_s
    return out


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("out_dir", type=Path)
    parser.add_argument("pairs", nargs="+")
    parser.add_argument("--alt", action="append", default=[])
    parser.add_argument("--out", type=Path, required=True)
    args = parser.parse_args()
    rows = {}
    for pair in args.pairs:
        base, cand = pair.split(":")
        rows[f"{cand}-vs-{base}"] = compare(args.out_dir, base, cand)
    for spec in args.alt:
        name, path = spec.split("=")
        key, cond = name.split(":")
        rows[key].setdefault("alternations", {})[cond] = alternation(Path(path))
    args.out.write_text(json.dumps(rows, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")
    for key, row in rows.items():
        print(key, "phase2_identical", row["phase2_identical"], "identical", row["all_visit_conditions_identical"],
              "problem", row["any_lost_conflict_or_bad"], "missing", row["missing"])
        for cond, v in row["conditions"].items():
            if v["gain"] or v["lost"] or v["conflict"] or v["bad"]:
                print("  ", cond, "lost", v["lost"], "gain", v["gain"], "conflict", v["conflict"], "bad", v["bad"])
        for extra in ("m", "ns4_restore", "ms"):
            if extra in row:
                print("  ", extra, row[extra])
        for cond, a in row.get("alternations", {}).items():
            print("  ", "alt", cond, {k: v for k, v in a.items() if k not in ("base", "candidate")})


if __name__ == "__main__":
    main()
