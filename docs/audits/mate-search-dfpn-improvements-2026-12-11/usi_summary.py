"""run_minase.py の結果CSVを、比較測定の comparison.csv（現行のminaseとfmcs）と並べて集計する。

usage: usi_summary.py <comparison.csv> <結果.csv>
重複を除いた144問を、作者が詰むとした122問と不詰とした22問に分けて数える。
"""
import csv
import statistics
import sys


def main():
    reference = {row["id"]: row for row in csv.DictReader(open(sys.argv[1]))}
    result = {row["id"]: row for row in csv.DictReader(open(sys.argv[2]))}
    mate = [i for i, row in reference.items() if row["noted_unsolvable"] == "False"]
    nomate = [i for i, row in reference.items() if row["noted_unsolvable"] == "True"]
    seconds = lambda i: int(result[i]["total_us"]) / 1e6

    def within(problems, verdict):
        times = sorted(seconds(i) for i in problems if result[i]["verified"] == verdict)
        return {
            "n": len(times),
            "le1s": sum(t <= 1 for t in times),
            "le10s": sum(t <= 10 for t in times),
            "le60s": sum(t <= 60 for t in times),
            "median": round(statistics.median(times), 3),
            "max": round(max(times), 2),
        }

    def reference_within(problems, solved, time_key):
        return [sum(solved(reference[i]) and float(reference[i][time_key]) <= limit for i in problems)
                for limit in (1, 10, 60, 1e9)]

    print("詰むとした122問: 試作", within(mate, "mate"))
    print("  現行 1秒/10秒/60秒/全体:", reference_within(mate, lambda r: r["minase"] == "mate", "minase_s"))
    print("  fmcs（上限255手、発見）:", reference_within(mate, lambda r: r["fmcs_255_found"] == "True", "fmcs_255_first_s"))
    print("不詰とした22問: 試作", within(nomate, "nomate"))
    print("  現行:", reference_within(nomate, lambda r: r["minase"] == "nomate", "minase_s"))
    print("  fmcs（上限255手、判定の完了）:", reference_within(nomate, lambda r: r["fmcs_255_outcome"] == "nomate", "fmcs_255_final_s"))
    print("結論を確定できなかった問題:", [
        (i, result[i]["core"], result[i]["verification"], result[i]["reason"])
        for i in mate + nomate if result[i]["verified"] not in ("mate", "nomate")])
    print("fmcsが同じ結論を得ていない問題:", [
        (i, result[i]["verified"], reference[i]["fmcs_255_outcome"]) for i in mate + nomate
        if (result[i]["verified"] == "mate" and reference[i]["fmcs_255_found"] != "True")
        or (result[i]["verified"] == "nomate" and reference[i]["fmcs_255_outcome"] != "nomate")])
    for low, high in ((3, 15), (17, 25), (27, 39), (41, 71)):
        band = [i for i in mate if low <= int(reference[i]["limit"]) <= high]
        print(f"作品集の手数 {low}〜{high}: {len(band)}問、試作 {sum(result[i]['verified'] == 'mate' for i in band)}、"
              f"現行 {sum(reference[i]['minase'] == 'mate' for i in band)}、"
              f"fmcs {sum(reference[i]['fmcs_255_found'] == 'True' for i in band)}")
    both = [i for i in mate if result[i]["verified"] == "mate" and reference[i]["minase"] == "mate"]
    print(f"現行と試作の両方が詰みを確定した{len(both)}問: 所要時間の合計 現行"
          f" {sum(float(reference[i]['minase_s']) for i in both):.1f}秒、試作 {sum(seconds(i) for i in both):.1f}秒、"
          f"訪問数の合計 現行 {sum(int(reference[i]['minase_visits']) for i in both)}、"
          f"試作 {sum(int(result[i]['visits']) for i in both)}")
    print("contradictions の合計:", sum(int(row["contradictions"]) for row in result.values()))
    print("試作が詰みの確定に10秒を超えた問題:", sorted(
        (round(seconds(i), 1), i) for i in mate if result[i]["verified"] == "mate" and seconds(i) > 10))


if __name__ == "__main__":
    main()
