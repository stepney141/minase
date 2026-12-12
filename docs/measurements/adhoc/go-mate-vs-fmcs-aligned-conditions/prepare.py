"""測定する問題の一覧 problems.csv（id, 作品集の手数, 作者が不詰とした作品か, SFEN）を書く。

引数: <fmcs-tsume-collectionの測定ディレクトリ> <測定ディレクトリ>
測定ディレクトリには、先の比較測定の convert.py が書いた positions.csv（150問）が必要である。
駒の並びと手数が同じ図は、先の比較測定（go-mate-vs-fmcs-tsume-collection/summarize.py）と同じ規則で
最初の1問だけを残す。
"""
import csv, re, sys
from pathlib import Path

SRC, B = Path(sys.argv[1]), Path(sys.argv[2])
# 作者が不詰とした作品（fmcs-tsume-collection/summarize.py と同じ表）。
NOTED_UNSOLVABLE = {
    "sns05", "sns11", "sns26", "sns20", "sm06", "sm08", "sm21", "sm23", "sm26", "sm27", "sm42", "sm43",
    "sm50", "sm45", "kh42", "kh10", "kh24", "kh46", "kh49", "kh52", "kh61", "kh67",
}

sfen = {r["id"]: r["sfen"] for r in csv.DictReader(open(B / "positions.csv"))}
seen, rows = {}, []
for p in csv.DictReader(open(SRC / "problems.csv")):
    key = " ".join(sorted(re.findall(r"\S+", p["body"])))
    if seen.setdefault(key, p["id"]) != p["id"]:
        continue
    rows.append({"id": p["id"], "limit": p["limit"], "noted_unsolvable": p["id"] in NOTED_UNSOLVABLE,
                 "sfen": sfen[p["id"]]})
with open(B / "problems.csv", "w", newline="") as f:
    w = csv.DictWriter(f, fieldnames=list(rows[0]))
    w.writeheader(); w.writerows(rows)
print("問題数", len(rows), "作者が不詰とした作品", sum(r["noted_unsolvable"] for r in rows),
      "局面（SFEN）の種類", len({r["sfen"] for r in rows}))
