#!/usr/bin/env python3
"""検討の版の結果を基準と比べ、設計書の完了条件の3つ目から6つ目を試算する。

python3 -B estimate.py <出力先> <基準のタグ> <検討の版のタグ> --out estimate.json

<出力先> にある <タグ>-cond-<条件>.json（measure.py の出力）を読む。
条件L、M、Pは基準と検討の版の両方を、条件M16は検討の版だけを読む。ない条件は飛ばす。
問題ごとの値は <out> と同じ名前の .csv に書く。局面と手順は書かない。
"""

from __future__ import annotations

import argparse
import csv
import json
from collections import Counter
from pathlib import Path

VISIT_LIMIT_M = 357_330_935
RSS_LIMIT_KIB = 130 * 1024
ATTACK_KINDS = ("cook", "non_limiting", "same_length_attack")


def load(out, tag, cond):
    path = out / f"{tag}-cond-{cond}.json"
    if not path.exists():
        return None
    return {r["id"]: r for r in json.loads(path.read_text(encoding="utf-8"))["records"]}


def stage(record, name):
    return next((s for s in record["stages"] if s["name"] == name), None)


def summary(record):
    return record.get("notes_summary") or {}


def complete(record):
    return summary(record).get("status") == "complete"


def answer(record):
    """置換表の容量を変えても変わらないはずの行。"""
    return (record["moves"], [n["raw"] for n in record["notes"]], summary(record).get("raw"))


def merge_counts(records):
    counts = Counter()
    for r in records.values():
        for n in r["notes"]:
            if "merge" in n:
                merged = "merged" if isinstance(n["merge"], int) else n["merge"]
                counts[f"{n['kind']}:{merged}"] += 1
                if isinstance(n["merge"], int):
                    counts[f"{n['kind']}:merge_distance_sum"] += n["merge"] - n["ply"] - 1
    return dict(sorted(counts.items()))


def compare(cond, base, cand):
    rows = []
    for pid, b in base.items():
        c = cand[pid]
        bm, cm = stage(b, "main_line"), stage(c, "main_line")
        same_progress = all(
            (stage(b, name) or {}).get(key) == (stage(c, name) or {}).get(key)
            for name in ("exists", "shortest", "main_line") for key in ("plies", "visits"))
        base_cooks = stage(b, "cooks") is not None
        examined = stage(c, "examined") is not None
        same_line = bool(b["moves"]) and b["moves"] == c["moves"]
        cook = b["cook"] or {}
        kept = None
        if same_line and cook.get("status") == "found":
            kept = any(n["ply"] == cook["ply"] and n["move"] == cook["move"]
                       and n["kind"] in (*ATTACK_KINDS, "final_move_cook") for n in c["notes"])
        elif same_line and cook.get("status") == "none" and complete(c):
            kept = not any(n["kind"] in ATTACK_KINDS for n in c["notes"])
        proto = c.get("proto") or {}
        rss_delta = (c["max_rss_kib"] - b["max_rss_kib"]
                     if b["max_rss_kib"] is not None and c["max_rss_kib"] is not None else None)
        rows.append(dict(
            cond=cond, id=pid, plies=(cm or bm or {}).get("plies"),
            base_visits=b["stats"]["visits"], visits=c["stats"]["visits"],
            base_main_line_visits=(bm or {}).get("visits"), main_line_visits=(cm or {}).get("visits"),
            same_progress_to_main_line=same_progress, base_cooks_stage=base_cooks, examined_stage=examined,
            selected_stage=stage(c, "selected") is not None, base_cook=cook.get("status"),
            same_line=same_line, base_conclusion_kept=kept,
            status=summary(c).get("status"), selection=summary(c).get("selection"),
            selection_reason=summary(c).get("selection_reason"), examined=summary(c).get("examined"),
            examined_reason=summary(c).get("examined_reason"), branches=summary(c).get("branches"),
            **{kind: summary(c).get(kind) for kind in (
                "variation", "final_reply_variation", "cook", "non_limiting", "same_length_attack",
                "final_move_cook", "undecided", "not_same_length", "shorter_variation", "final_unescaping")},
            base_rss_kib=b["max_rss_kib"], rss_kib=c["max_rss_kib"], rss_delta_kib=rss_delta,
            **{key: proto.get(key) for key in (
                "nodes", "edges", "graph_bytes", "visits_onpath_attack", "visits_onpath_defence",
                "visits_offpath", "queries_attack", "queries_defence", "plays_attack", "plays_defence",
                "undecided_reasons", "offpath_nodes", "max_offpath_depth")},
        ))
    return rows


def hist_sum(records, key):
    total = []
    for r in records.values():
        text = (r.get("proto") or {}).get(key)
        if text is None:
            continue
        values = [int(v) for v in str(text).split(",")]
        total += [0] * (len(values) - len(total))
        for i, v in enumerate(values):
            total[i] += v
    return total


def aggregate(cond, rows, cand):
    n = len(rows)
    out = dict(
        problems=n,
        base_visits=sum(r["base_visits"] for r in rows),
        visits=sum(r["visits"] for r in rows),
        same_progress_to_main_line=sum(r["same_progress_to_main_line"] for r in rows),
        base_cooks_stage=sum(r["base_cooks_stage"] for r in rows),
        examined_where_base_had_cooks=sum(r["base_cooks_stage"] and r["examined_stage"] for r in rows),
        examined_lost=[r["id"] for r in rows if r["base_cooks_stage"] and not r["examined_stage"]],
        same_line=sum(r["same_line"] for r in rows),
        base_conclusion_checked=sum(r["base_conclusion_kept"] is not None for r in rows),
        base_conclusion_lost=[r["id"] for r in rows if r["base_conclusion_kept"] is False],
        complete=sum(r["status"] == "complete" for r in rows),
        selected=sum(r["selection"] == "selected" for r in rows),
        incomplete={r["id"]: dict(selection_reason=r["selection_reason"], examined=r["examined"],
                                  examined_reason=r["examined_reason"], branches=r["branches"],
                                  undecided=r["undecided"], undecided_reasons=r["undecided_reasons"])
                    for r in rows if r["status"] != "complete"},
        max_rss_delta_kib=max((r["rss_delta_kib"] for r in rows if r["rss_delta_kib"] is not None),
                              default=None),
        rss_over_limit=[r["id"] for r in rows
                        if r["rss_delta_kib"] is not None and r["rss_delta_kib"] > RSS_LIMIT_KIB],
        max_graph_bytes=max((r["graph_bytes"] or 0 for r in rows), default=0),
        max_nodes=max((r["nodes"] or 0 for r in rows), default=0),
        visits_onpath_attack=sum(r["visits_onpath_attack"] or 0 for r in rows),
        visits_onpath_defence=sum(r["visits_onpath_defence"] or 0 for r in rows),
        visits_offpath=sum(r["visits_offpath"] or 0 for r in rows),
        note_counts={kind: sum(r[kind] or 0 for r in rows) for kind in (
            "variation", "final_reply_variation", "cook", "non_limiting", "same_length_attack",
            "final_move_cook", "undecided", "not_same_length", "shorter_variation", "final_unescaping")},
        merges=merge_counts(cand),
        hist_attack=hist_sum(cand, "hist_attack"),
        hist_defence=hist_sum(cand, "hist_defence"),
    )
    if cond == "m":
        out["condition_5"] = dict(
            all_complete_and_selected=out["complete"] == n and out["selected"] == n,
            visits_ratio=out["visits"] / out["base_visits"],
            visits_within_limit=out["visits"] <= VISIT_LIMIT_M,
            rss_within_limit=not out["rss_over_limit"],
        )
    return out


def capacity(big, small):
    both = [pid for pid in big if complete(big[pid]) and complete(small[pid])]
    differing = [pid for pid in both if answer(big[pid]) != answer(small[pid])]
    return dict(
        complete_m=sum(complete(r) for r in big.values()),
        complete_m16=sum(complete(r) for r in small.values()),
        complete_in_both=len(both),
        differing=differing,
        same_main_line_all=sum(big[pid]["moves"] == small[pid]["moves"] for pid in big),
        m16_incomplete_reasons=dict(Counter(
            f"{summary(r).get('selection_reason')}/{summary(r).get('examined_reason')}"
            for r in small.values() if not complete(r))),
    )


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("out_dir", type=Path)
    parser.add_argument("base")
    parser.add_argument("candidate")
    parser.add_argument("--out", required=True, type=Path)
    args = parser.parse_args()
    result, rows = {}, []
    for cond in ("l", "m", "p"):
        base, cand = load(args.out_dir, args.base, cond), load(args.out_dir, args.candidate, cond)
        if base is None or cand is None:
            continue
        cond_rows = compare(cond, base, cand)
        rows += cond_rows
        result[cond] = aggregate(cond, cond_rows, cand)
    big, small = load(args.out_dir, args.candidate, "m"), load(args.out_dir, args.candidate, "m16")
    if big is not None and small is not None:
        result["condition_6"] = capacity(big, small)
    with args.out.open("x", encoding="utf-8") as f:
        json.dump(result, f, ensure_ascii=False, indent=2)
        f.write("\n")
    with args.out.with_suffix(".csv").open("x", encoding="utf-8", newline="") as f:
        writer = csv.DictWriter(f, fieldnames=list(rows[0]))
        writer.writeheader()
        writer.writerows(rows)
    print(json.dumps(result, ensure_ascii=False, indent=2))


if __name__ == "__main__":
    main()
