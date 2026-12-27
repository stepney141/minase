#!/usr/bin/env python3
"""合流する注記のそれぞれについて、分岐から合流までの間に、本手順と着手が一致する手数があるかを調べる。

minaseのグラフから作った合流する手順（最も早い合流点まで）と、fmcsの本手順を比べる。
分岐の手から合流の手までの各手の区分（code）の並びも書く。着手の一致は、
fmcsの FUN_140012840 が比べる項目（駒、移動元、移動先、経由升、経由升で取った駒、成否）で判定する。
結果を work/segment_check.csv に書き、区分ごとの件数を表示する。引数は compare.py と同じ。
"""
import argparse
import csv
import json
from collections import Counter
from pathlib import Path

from compare import Ctx, Problem, compare_main, compare_notes, load_fmcs, path_after
from fmcslib import load_graph, split_move


def descriptor(p, line, k):
    board = p.board(line[:k])
    frm, mid, to, promote = split_move(line[k])
    via = mid if mid in board and mid != frm else None
    return board[frm][0], board[frm][2], frm, to, via, board.get(via), promote


def code(a, b):
    """FUN_140012840 の返り値に当たる区分。0: 同じ、2: 駒だけ違う、3: 移動元だけ違う、4: それ以外。"""
    if a == b:
        return "0"
    if a[2:] == b[2:]:
        return "2"
    if a[:2] + a[3:] == b[:2] + b[3:]:
        return "3"
    return "4"


def main():
    ap = argparse.ArgumentParser(description=__doc__)
    for name in ("minase-json", "problems", "fmcs-dir", "graphs", "engine", "eval-file", "wineprefix", "work", "out"):
        ap.add_argument(f"--{name}", type=Path, required=True)
    ap.add_argument("--launcher", default="compute taskset -c 8-19")
    ap.add_argument("--limit-min", type=int, default=5)
    args = ap.parse_args()
    with args.problems.open(encoding="utf-8", newline="") as f:
        sfens = {r["id"]: r["sfen"] for r in csv.DictReader(f) if r["noted_unsolvable"] == "False" and r["id"] != "kh01"}
    records = json.loads(args.minase_json.read_text(encoding="utf-8"))["records"]
    with (args.out / "discrepancies.csv").open(encoding="utf-8", newline="") as f:
        disc = {(r["id"], int(r["ply"]), r["move"]): r for r in csv.DictReader(f)}
    ctx = Ctx(args)
    out, counts, patterns, lion_counts = [], Counter(), Counter(), Counter()
    for rec in records:
        p = Problem(ctx, rec["id"], sfens[rec["id"]], rec, load_graph(args.graphs / f"{rec['id']}.txt"))
        load_fmcs(p)
        if p.fm_main is None:
            continue
        compare_main(p)
        if p.not_edge is not None:
            continue
        n = len(p.fm_main)
        for row in compare_notes(p):
            if row["merge"] is None or row["minase"] not in ("non_limiting", "variation_merge"):
                continue
            ply, merge = row["ply"], row["merge"]
            line = path_after(p, row, True)
            same = [k + 1 for k in range(ply + 1, merge) if descriptor(p, line, k) == descriptor(p, p.fm_main, k)]
            codes = "".join(code(descriptor(p, line, k), descriptor(p, p.fm_main, k)) for k in range(ply, merge))
            lions = [0, 0]   # 分岐より前に、攻め方と受け方が獅子か成獅子を取った回数
            for k in range(ply):
                board = p.board(p.fm_main[:k])
                frm, mid, to, _ = split_move(p.fm_main[k])
                for sq in (to, mid):
                    if sq and sq != frm and sq in board and (board[sq][0], board[sq][2]) in (("n", False), ("o", True)):
                        lions[k % 2] += 1
            d = disc.get((p.id, ply, row["move"]))
            if row["fmcs"] == row["minase"]:
                group = "一致"
            elif d is None:
                group = "対象外（fmcsが検討を終えていない）"
            elif d["class"] == "説明済み":
                group = "説明済み（設計書の理由）"
            else:
                group = (d["fmcs_note"] == "なし" and "注記なし・" or "合流の有無・") + d["criterion_met"]
            fm_merge = min(p.fm_merge[(ply, row["move"])]) if p.fm_merge.get((ply, row["move"])) else ""
            counts[(group, row["minase"], bool(same))] += 1
            patterns[(group, row["minase"], codes if len(codes) <= 8 else codes[:3] + "…" + codes[-3:])] += 1
            out.append({"id": p.id, "ply": ply, "move": row["move"], "minase": row["minase"], "group": group,
                        "plies": n, "minase_merge": merge, "fmcs_merge": fm_merge,
                        "same_move_plies_between": " ".join(map(str, same)), "codes": codes,
                        "lion_captures_before_by_attacker": lions[0], "lion_captures_before_by_defender": lions[1]})
            lion_counts[(group, row["minase"], "獅子の捕獲あり" if sum(lions) else "獅子の捕獲なし")] += 1
    ctx.ref.close()
    with (args.work / "segment_check.csv").open("w", encoding="utf-8", newline="") as f:
        w = csv.DictWriter(f, fieldnames=list(out[0]))
        w.writeheader(); w.writerows(out)
    for key, v in sorted(counts.items()):
        print(v, *key)
    print("分岐より前の本手順に、獅子か成獅子の捕獲があるか")
    for key, v in sorted(lion_counts.items()):
        print(v, *key)
    print("分岐から合流までの着手の区分の並び")
    for key, v in sorted(patterns.items()):
        print(v, *key)


if __name__ == "__main__":
    main()
