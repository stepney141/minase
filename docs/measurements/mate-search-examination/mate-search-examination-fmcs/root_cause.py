#!/usr/bin/env python3
"""未説明に残った11件の原因の調査の結果を、discrepancies.csv と summary.json に反映する。

trace_judge.py の後に実行する。判定は、逆コンパイル結果（data/fmcs-spec-research/ghidra/out/fmcs.c）の読解と
fmcsの実行で行ったもので、このスクリプトは結果の表を書き込むだけである。根拠は 測定記録（mate-search-examination-fmcs.md） の
「未説明に残った11件の原因」の節にある。
"""
import argparse
import csv
import json
from collections import Counter
from pathlib import Path

L1 = "(i) 逆コンパイルと実行の両方で確かめた"
MARK = ("fmcsの局面の鍵は、獅子または成獅子を取った印を含む。探索中に子の局面を作る処理は、次の手で親の印を外すが、"
        "手順を再生して局面を作り直す処理は外さない。このため、")
DECOMP = ("逆コンパイル: 印を足すのは FUN_14000d3e0 @14000d3e0（8786〜8797行）と FUN_140018f50 @140018f50。親の印を外すのは "
          "FUN_14000dc30 @14000dc30（9176〜9183行）。外さずに親の鍵を写すのは FUN_14000dee0 @14000dee0（9273〜9275行）で、手順を集める "
          "FUN_140016030 @140016030（15365〜15395行）が使う。")
NODE = (MARK + "獅子の捕獲の後に別々の時点で作られた節点の鍵が、同じ局面でも印の分だけ食い違う。非限定の判定（FUN_140011d00 の前半）は、"
        "詰上がりの鍵が本手順と同じ手順について、着手の違う手数の先で節点の鍵が本手順と一致する手数を探すが、合流した後の節点の鍵が"
        "印の値だけ違うので一致せず、非限定を登録しない")
NODE_EV = ("実行（デバッガ）: lion_mark_check.py。fmcsの本手順を分岐の直前まで手順指定した実行を winedbg と gdb で動かし、"
           "FUN_140011d00 の入口で手順の表を読んだ。合流する手順は、詰上がりの鍵が2本とも本手順と同じで、最後に着手が違う手数より後の"
           "節点の鍵は、受け方の鍵だけが本手順と違い、その差は 0x1400bb1c8 の値（獅子を移動先で取った印）に等しい。この手順に対する"
           "注記の登録（FUN_140016780）は呼ばれない（読んだ値は work/dbg/<id>_<分岐までの手数>/trace.jsonl）。"
           "本手順は、分岐より前に受け方が獅子を1回取っている。" + DECOMP +
           "節点の鍵の一致を見るのは FUN_140011d00 @140011d00 の 12311〜12318行。どの工程で作った節点が印を持つかは追っていない。")
FINAL = (MARK + "手順を集めるときに作り直す詰上がりの鍵に、印の付く捕獲の回数の偶奇が残る。本手順と合流する手順とで、"
         "成った麒麟（成獅子）を取るか不成の麒麟を取るかが違うので、盤面が同じでも詰上がりの鍵が一致せず、非限定の判定に入らない")
FINAL_EV = ("実行（デバッガ）: lion_mark_check.py。FUN_140011d00 の入口で読んだ手順の表で、分岐の手を通り詰上がりの盤面が本手順と同じ手順の"
            "詰上がりの鍵は、本手順の鍵と、{} の値（{}）だけ違う（work/dbg/{}/trace.jsonl）。" + DECOMP +
            "詰上がりの鍵と手数の一致を非限定の条件にするのは FUN_140011d00 @140011d00 の 12293〜12295行。")
ROWS = {
    ("sm19", 2, "5e5c"): (FINAL, FINAL_EV.format("0x1400bb1c8", "獅子を移動先で取った印", "sm19_2"), L1),
    ("kh60", 0, "6f6d+"): (FINAL, FINAL_EV.format("0x1400bb1c0", "獅子を経由升で取った印", "kh60_0"), L1),
    ("sns06", 27, "4l3k"): (
        "余詰の検索で得た手順が、詰上がりが本手順と同じなら、本手順と違う区間ごとに非限定が付く（FUN_140011d00 の前半）。"
        "この判定は、その区間の応手が最善かどうかを見ない。余詰の検索は上限の手数以内の詰みを1つ見つければ止まるので、"
        "最善でない応手に、最短でない詰みが付いた手順が木に残る",
        "fmcs.c: FUN_140011d00 @140011d00 の 12293〜12322行と 12396〜12413行。実行: work/fmcs_runs/xx301/sns06/out.fmo の "
        "10471519〜11711674行と11711675〜12818806行（9手目の別の手を起点とする余詰の検索）に、28手目がこの応手で、通算33手の詰みと"
        "決まった末端までの手順がある。出力には同じ9手目の手の「非限定：9手目…から24手目まで」もある。"
        "この応手までを手順指定すると31手の詰みを返す（work/fmcs_runs/forced/sns06_27_4l3k/out.fmo）。", L1),
    ("sm25", 17, "c9牛<bA"): (
        NODE.replace("一致せず、非限定を登録しない", "一致しない") + "。この注記は、14手目から本手順と着手が違い、詰上がりが本手順と同じ手順（受け方が飛牛を"
        "捨てる手を18手目に回した手順）に付いたものである。前半の走査は、節点の鍵が一致する手数を見つけられないまま1手ずつ進み、"
        "最終手の1つ前（18手目）の着手が違うことだけを見て「最終手前変化」を登録する。それより前の着手が本手順と同じかどうかは見ない",
        "実行（デバッガ）: fmcs_gdb.py --run-dir data/fmcs-tsume-collection/runs/sm25 --options /L2。FUN_140016780 が種類 0x200、"
        "手数18で呼ばれるときの手順（表の4番）は、本手順と14〜19手目の着手が違い、詰上がりの鍵は同じ。19手目の節点の鍵は"
        "受け方の鍵だけが本手順と違い、差は 0x1400bb1c8 の値に等しい（work/dbg/sm25/trace.jsonl）。" + DECOMP +
        "最終手の1つ前で登録するのは FUN_140011d00 @140011d00 の 12302〜12305行。", L1),
}
for key in (("kh12", 16, "6j8h"), ("kh15", 12, "6h5h5g"), ("kh28", 8, "7b7c"), ("kh47", 10, "6d5d5e"),
            ("kh39", 18, "5c6b"), ("sm30", 16, "8c7d"), ("kh34", 8, "4b4c")):
    ROWS[key] = (NODE, NODE_EV, L1)
NEW = ["root_cause", "root_cause_evidence", "root_cause_level"]


def main():
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("--out", type=Path, required=True)
    args = ap.parse_args()
    src = args.out / "discrepancies.csv"
    with src.open(encoding="utf-8", newline="") as f:
        rows = list(csv.DictReader(f))
    fields = [c for c in rows[0] if c not in NEW] + NEW
    alt, used = Counter(), set()
    for r in rows:
        key = (r["id"], int(r["ply"]), r["move"])
        r.update(dict(zip(NEW, ROWS.get(key, ("", "", "")))))
        if key in ROWS:
            if r["class"] != "未説明" or r["criterion_met"] not in ("満たさない", "対象外"):
                raise SystemExit(f"{key}: 調査の対象の行の分類が、調査の時点と違う")
            used.add(key)
            alt["説明済み"] += 1
        elif r["class"] != "未説明" or r["criterion_met"] == "満たす":
            alt["説明済み"] += 1
        elif r["criterion_met"] == "判定できない":
            alt["証拠不足"] += 1
        else:
            raise SystemExit(f"{key}: 未説明のまま残る行が、原因の調査の表にない")
    if used != set(ROWS):
        raise SystemExit(f"原因の調査の表の行が discrepancies.csv にない: {sorted(set(ROWS) - used)}")
    with src.open("w", encoding="utf-8", newline="") as f:
        w = csv.DictWriter(f, fieldnames=fields)
        w.writeheader(); w.writerows(rows)
    path = args.out / "summary.json"
    summary = json.loads(path.read_text(encoding="utf-8"))
    # (i) を説明済み、(ii) を証拠不足、(iii) を未説明として、2つの動作を理由に加えた数え方をさらに数え直したもの。
    summary["additional_investigation"]["classification_after_root_cause_investigation"] = {
        k: alt[k] for k in ("説明済み", "証拠不足", "未説明")}
    summary["additional_investigation"]["root_cause_levels"] = dict(Counter(v[2] for v in ROWS.values()))
    path.write_text(json.dumps(summary, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")
    print(json.dumps(summary["additional_investigation"], ensure_ascii=False, indent=1))


if __name__ == "__main__":
    main()
