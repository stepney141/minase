"""minase の go mate と fmcs の結果を問題ごとに突き合わせ、要約を出す。

引数: <測定ディレクトリ> <fmcs-tsume-collectionの測定ディレクトリ>
測定ディレクトリの minase.csv、fmcs-first.csv、fmcs-any255.csv を読み、comparison.csv を書く。
"""
import csv, re, statistics as st, sys
from pathlib import Path

B, SRC = Path(sys.argv[1]), Path(sys.argv[2])
# 作者が不詰とした作品（fmcs-tsume-collection/summarize.py と同じ表）。
NOTED_UNSOLVABLE = {
    "sns05", "sns11", "sns26", "sns20", "sm06", "sm08", "sm21", "sm23", "sm26", "sm27", "sm42", "sm43",
    "sm50", "sm45", "kh42", "kh10", "kh24", "kh46", "kh49", "kh52", "kh61", "kh67",
}


def load(name):
    return {r["id"]: r for r in csv.DictReader(open(B / name))}


problems = list(csv.DictReader(open(SRC / "problems.csv")))
seen = {}
first_of = {p["id"]: seen.setdefault(" ".join(sorted(re.findall(r"\S+", p["body"]))), p["id"]) for p in problems}
minase, first, any255 = load("minase.csv"), load("fmcs-first.csv"), load("fmcs-any255.csv")

rows = []
for p in problems:
    i = p["id"]
    if first_of[i] != i:
        continue
    m, f, a = minase[i], first[i], any255[i]
    rows.append({
        "id": i, "limit": p["limit"], "noted_unsolvable": i in NOTED_UNSOLVABLE,
        "minase": m["verified"], "minase_core": m["core"], "minase_reason": m["reason"],
        "minase_s": f"{int(m['total_us']) / 1e6:.3f}", "minase_visits": m["visits"], "minase_nodes": m["nodes"],
        "minase_verifier_positions": m["verifier_positions"],
        "fmcs_limit_found": f["first_mate_len"] != "", "fmcs_limit_outcome": f["outcome"],
        "fmcs_limit_first_s": f["first_mate_s"], "fmcs_limit_first_nodes": f["first_mate_nodes"],
        "fmcs_limit_final_s": f["final_s"], "fmcs_limit_final_nodes": f["final_nodes"],
        "fmcs_255_found": a["first_mate_len"] != "", "fmcs_255_first_s": a["first_mate_s"],
        "fmcs_255_first_nodes": a["first_mate_nodes"],
        "fmcs_255_outcome": a["outcome"], "fmcs_255_final_s": a["final_s"], "fmcs_255_final_nodes": a["final_nodes"],
    })
with open(B / "comparison.csv", "w", newline="") as f:
    w = csv.DictWriter(f, fieldnames=list(rows[0]))
    w.writeheader(); w.writerows(rows)


def count(xs, pred):
    return sum(1 for x in xs if pred(x))


def quantiles(values):
    v = sorted(values)
    if not v:
        return "-"
    return f"中央値 {st.median(v):.3g}, 90% {v[min(len(v) - 1, int(0.9 * len(v)))]:.3g}, 最大 {v[-1]:.3g}"


print("全問", len(problems), "重複除去後", len(rows))
for label, xs in (("作者が詰とする", [r for r in rows if not r["noted_unsolvable"]]),
                  ("作者が不詰とする", [r for r in rows if r["noted_unsolvable"]])):
    print(f"\n== {label} {len(xs)} 問")
    print("minase 検証後:", {k: count(xs, lambda r: r["minase"] == k) for k in ("mate", "nomate", "unknown")})
    print("minase 探索核:", {k: count(xs, lambda r: r["minase_core"] == k) for k in ("mate", "nomate", "unknown")})
    print("minase 不明の理由:", {k: count(xs, lambda r: r["minase"] == "unknown" and (r["minase_core"], r["minase_reason"]) == k)
                              for k in sorted({(r["minase_core"], r["minase_reason"]) for r in xs if r["minase"] == "unknown"})})
    print("fmcs 作者の手数を上限: 詰みを発見", count(xs, lambda r: r["fmcs_limit_found"]),
          "結果", {k: count(xs, lambda r: r["fmcs_limit_outcome"] == k) for k in ("mate", "nomate", "timeout", "killed")})
    print("fmcs 上限255手: 詰みを発見", count(xs, lambda r: r["fmcs_255_found"]), "結果", {k: count(xs, lambda r: r["fmcs_255_outcome"] == k) for k in ("mate", "nomate", "timeout", "killed")})
    solved = [r for r in xs if r["minase"] == "mate"]
    print("minase が詰みを確定した問題の所要秒:", quantiles([float(r["minase_s"]) for r in solved]))
    for t in (1, 10, 60, 300):
        print(f"  {t}秒以内: minase {count(solved, lambda r: float(r['minase_s']) <= t)},",
              f"fmcs（作者の手数、発見） {count(xs, lambda r: r['fmcs_limit_found'] and int(r['fmcs_limit_first_s']) <= t)},",
              f"fmcs（255手、発見） {count(xs, lambda r: r['fmcs_255_found'] and int(r['fmcs_255_first_s']) <= t)},",
              f"fmcs（255手、出力まで） {count(xs, lambda r: r['fmcs_255_outcome'] == 'mate' and int(r['fmcs_255_final_s']) <= t)}")
    for lo, hi in ((1, 15), (17, 25), (27, 39), (41, 99)):
        band = [r for r in xs if lo <= int(r["limit"]) <= hi]
        if band:
            print(f"  {lo}-{hi}手 {len(band)}問: minase 詰み {count(band, lambda r: r['minase'] == 'mate')},",
                  f"不詰 {count(band, lambda r: r['minase'] == 'nomate')},",
                  f"fmcs（作者の手数）発見 {count(band, lambda r: r['fmcs_limit_found'])},",
                  f"fmcs（255手）発見 {count(band, lambda r: r['fmcs_255_found'])}")
    both = [r for r in solved if r["fmcs_255_outcome"] == "mate"]
    print("両方が詰みを出した問題（fmcsは255手）", len(both))
    if both:
        print("  minase の展開節点数:", quantiles([int(r["minase_nodes"]) for r in both]))
        print("  minase の総訪問数:", quantiles([int(r["minase_visits"]) for r in both]))
        print("  fmcs の展開局面数:", quantiles([int(r["fmcs_255_final_nodes"]) for r in both]))
        print("  minase の総訪問数 ÷ fmcs の展開局面数:", quantiles([int(r["minase_visits"]) / int(r["fmcs_255_final_nodes"]) for r in both]))
    print("minase が詰みを確定し、fmcs（255手）が詰みを発見できず:", [r["id"] for r in solved if not r["fmcs_255_found"]])
    print("fmcs（255手）が詰みを発見し minase が詰みを確定できず:", count(xs, lambda r: r["fmcs_255_found"] and r["minase"] != "mate"))
    print("fmcs（作者の手数）が詰みを発見し minase が詰みを確定できず:", count(xs, lambda r: r["fmcs_limit_found"] and r["minase"] != "mate"))
    print("結論の食い違い（一方が詰み、他方が不詰）:",
          [(r["id"], r["minase"], r["fmcs_limit_outcome"], r["fmcs_255_outcome"]) for r in xs
           if (r["minase"] == "nomate" and (r["fmcs_limit_found"] or r["fmcs_255_found"]))
           or (r["minase"] == "mate" and r["fmcs_255_outcome"] == "nomate")])
    print("minase が詰み、fmcs が作者の手数以内で不詰:", [r["id"] for r in xs if r["minase"] == "mate" and r["fmcs_limit_outcome"] == "nomate"])

unsolved = [r for r in rows if r["minase"] == "unknown"]
print("\nminase の総訪問速度（訪問/秒、5分で不明の問題）:", quantiles([int(r["minase_visits"]) / float(r["minase_s"]) for r in unsolved]))
