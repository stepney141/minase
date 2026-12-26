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

L1, L2, L3 = "(i) 逆コンパイルと実行の両方で確かめた", "(ii) 逆コンパイルだけで推定した", "(iii) 特定できなかった"
KEY = ("手順を集める処理（FUN_140016030）が詰上がりの鍵を作り直すとき、獅子または成獅子を取った印が手順に沿って累積する"
       "（探索中の鍵は直前の手の分だけを持つ）。本手順と合流する手順とで、印の付く捕獲の回数の偶奇が違うので、"
       "盤面が同じでも詰上がりの鍵が一致せず、非限定の判定（FUN_140011d00 の前半）に入らない")
KEY_EV = ("fmcs.c: FUN_140016030 @140016030 の 15365〜15395行が FUN_14000dee0 @14000dee0（親の鍵を写すだけ。9273〜9275行）と "
          "FUN_14000d3e0 @14000d3e0／FUN_140018f50 @140018f50（印を足す。8786〜8797行）で手順を再生する。探索中の局面を作る "
          "FUN_14000dc30 @14000dc30 は親の印を外す（9176〜9183行）。FUN_140011d00 @140011d00 の 12293〜12295行が詰上がりの鍵と手数の"
          "一致を非限定の条件にする。実行では確かめていない。")
SAME_FROM = ("特定できなかった。共通点は、分岐の手で駒が本手順と別の升へ進み、後の手で本手順と同じ升へ入って合流すること"
             "（合流する手が、本手順の手と移動元だけ違う）。この形の7件すべてで、fmcsは非限定を出力しない")
SAME_FROM_EV = ("fmcsの木にこの手順が末端まで展開されていること（evidence_location の区間）と、分岐の直前までだけを手順指定した実行でも"
                "結果が同じこと（探索の経過によらない）は確かめた。FUN_140011d00 @140011d00（12296〜12322行、12396〜12413行）の読解では、"
                "この形の手順に非限定が付くはずであり、読解が実際の動作と合っていない。")
ROWS = {
    ("sm19", 2, "5e5c"): (KEY, KEY_EV + " この件: 本手順は4手目に成麒麟（成獅子）、6手目に獅子を受け方が取る（2回）。合流する手順は4手目に不成の麒麟、"
                          "6手目に獅子を取る（1回）。", L2),
    ("kh60", 0, "6f6d+"): (KEY, KEY_EV + " この件: 本手順は2手目に経由升で不成の麒麟を取る（0回）。合流する手順は成麒麟（成獅子）を取る（1回）。", L2),
    ("sns06", 27, "4l3k"): (
        "余詰の検索で得た手順が、詰上がりが本手順と同じなら、本手順と違う区間ごとに非限定が付く（FUN_140011d00 の前半）。"
        "この判定は、その区間の応手が最善かどうかを見ない。余詰の検索は上限の手数以内の詰みを1つ見つければ止まるので、"
        "最善でない応手に、最短でない詰みが付いた手順が木に残る",
        "fmcs.c: FUN_140011d00 @140011d00 の 12293〜12322行と 12396〜12413行。実行: work/fmcs_runs/xx301/sns06/out.fmo の "
        "10471519〜11711674行と11711675〜12818806行（9手目の別の手を起点とする余詰の検索）に、28手目がこの応手で、通算33手の詰みと"
        "決まった末端までの手順がある。出力には同じ9手目の手の「非限定：9手目…から24手目まで」もある。"
        "この応手までを手順指定すると31手の詰みを返す（work/fmcs_runs/forced/sns06_27_4l3k/out.fmo）。", L1),
    ("sm25", 17, "c9牛<bA"): (
        "特定できなかった。この注記は、17手目まで本手順と着手が一致し18手目が違う手順に付く形（FUN_140011d00 の後半の末尾）だが、"
        "本手順の17手目の後の局面にこの駒はない",
        "fmcs.c: FUN_140011d00 @140011d00 の 12369〜12384行（最終手前変化を登録する箇所）。受け方が飛牛と成角を捨てる手と玉の手の順序を"
        "入れ替えた同手数の手順が複数あることは確かめた（minaseの本手順は18手目がこの飛牛の手である）。"
        "注記がどの手順から作られたかは、探索の記録が手順の集計を書かないので確かめられなかった。", L3),
}
for key in (("sm30", 16, "8c7d"), ("kh12", 16, "6j8h"), ("kh15", 12, "6h5h5g"), ("kh28", 8, "7b7c"), ("kh34", 8, "4b4c"),
            ("kh47", 10, "6d5d5e"), ("kh39", 18, "5c6b")):
    ROWS[key] = (SAME_FROM, SAME_FROM_EV, L3)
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
            alt[{L1: "説明済み", L2: "証拠不足", L3: "未説明"}[r["root_cause_level"]]] += 1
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
