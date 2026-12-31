#!/usr/bin/env python3
"""同じディレクトリのTSVから、敗因分析の本文に載せた集計値を出力する。"""

import csv
import statistics
from collections import Counter, defaultdict
from pathlib import Path


def read(name):
    with Path(__file__).with_name(name).open(encoding="utf-8") as file:
        return list(csv.DictReader(file, delimiter="\t"))


def wilson(points, games, z=1.96):
    """得点率の95%信頼区間（Wilson法）。引き分けと手数上限は0.5点とする。"""
    rate, scale = points / games, 1 + z * z / games
    center = (rate + z * z / (2 * games)) / scale
    half = z * (rate * (1 - rate) / games + z * z / (4 * games * games)) ** 0.5 / scale
    return 100 * (center - half), 100 * (center + half)


print("# 対局中に採用した探索結果")
searches = read("bot-searches.tsv")
# 456手目は主ワーカーと補助ワーカーの最善手が同じで、評価値により投了した。
print(Counter(s["source"] for s in searches), "補助ワーカーで手が変わった数", sum(s["source"] == "helper" and s["move"] not in (s["main_move"], "resign") for s in searches))
print("68手目以降の思考時間ms", sorted({int(s["own_ms"]) for s in searches if int(s["ply"]) >= 68})[:: 2])

print("\n# 指し継ぎの成績（後手から見た勝、負、分、手数上限、得点率、95%信頼区間）")
games = defaultdict(Counter)
for game in read("selfplay.tsv"):
    games[game["net"], game["start"]][game["result"]] += 1
for (net, start), result in games.items():
    total, points = result.total(), result["white"] + (result["draw"] + result["limit"]) / 2
    low, high = wilson(points, total)
    print(net, start, *(result[k] for k in ("white", "black", "draw", "limit")), f"{100 * points / total:.0f}% [{low:.0f}, {high:.0f}]", sep="\t")

print("\n# 全手の再探索")
rescan = {int(r["ply"]): r for r in read("rescan.tsv")}
print("局面数", len(rescan), "探索局面数の中央値", statistics.median(int(r["nodes"]) for r in rescan.values()))
for ply in range(101, 456, 2):
    change = int(rescan[ply + 1]["score"]) - int(rescan[ply]["score"]) if "mate" not in rescan[ply + 1]["score"] + rescan[ply]["score"] else 0
    if abs(change) >= 300:
        print(f"先手の{ply}手目 {rescan[ply]['played']}の後に{change:+d}")

print("\n# 駒種ごとの補正（後手から見た値）")
corrections = defaultdict(lambda: defaultdict(list))
for item in read("correction.tsv"):
    corrections[item["position"]][item["piece"]].append(float(item["correction"]))
for position, pieces in corrections.items():
    print(position, "手後の補正の合計", f"{sum(map(sum, pieces.values())):.1f}")
    kinds = {k.upper(): (sum(pieces.get(k.lower(), [])), sum(pieces.get(k.upper(), []))) for k in pieces}
    for kind, (gote, sente) in sorted(kinds.items(), key=lambda item: -abs(sum(item[1]))):
        print(kind, "後手の駒", f"{gote:.1f}", "先手の駒", f"{sente:.1f}", "計", f"{gote + sente:.1f}", sep="\t")
    rest = [k for k in kinds if k not in "CSGPEK"]
    print(f"金銀銅、歩兵、醉象、王駒を除く{len(rest)}種", *(f"{sum(kinds[k][i] for k in rest):.1f}" for i in (0, 1)), sep="\t")
    for piece in "PgscSCE":
        print(piece, sorted(pieces[piece]))

print("\n# 446手目からの再現60回")
replays = read("replays.tsv")
for ply in ("446", "448", "450", "452", "454"):
    rows = [r for r in replays if r["ply"] == ply]
    print(ply, "平均局面数", f"{statistics.mean(int(r['nodes']) for r in rows) / 1e6:.1f}M", Counter(r["move"] for r in rows).most_common())

print("\n# 454手目で採用するワーカーの選び方を変えたときに3c4dを選ぶ回数")
runs = []
for r in replays:
    if r["ply"] == "454":
        fields = [w.split(":") for w in r["workers"].split()]
        runs.append((r["move"], [dict(id=int(w), iteration=int(i), depth=int(d), move=m, own=own == "1", anyone=a == "1") for w, i, d, m, _, _, own, a in fields]))


def deepest(workers):
    return max(workers, key=lambda w: (w["iteration"], -w["id"]))


rules = {
    "最も深い反復（現行）": deepest,
    "主ワーカーだけ": lambda workers: workers[0],
    "実際の探索の深さが最大": lambda workers: max(workers, key=lambda w: (w["depth"], -w["id"])),
    "自分の後の窓で値が下がった手を除く": lambda workers: deepest([w for w in workers if not w["own"]] or workers),
    "どれかの窓で値が下がった手を除く": lambda workers: deepest([w for w in workers if not w["anyone"]] or workers),
}
for name, rule in rules.items():
    print(name, sum(rule(workers)["move"] == "3c4d" for _, workers in runs), sep="\t")
print("現行の規則とエンジンの着手が一致した回数", sum(deepest(workers)["move"] == move for move, workers in runs))

print("\n# 減深を変えた探索")
reductions = defaultdict(list)
for r in read("reductions.tsv"):
    reductions[r["position"], r["reduction"]].append(r)
for (position, reduction), rows in reductions.items():
    if position == "ply-452":
        print("452手目", reduction, Counter(r["move"] for r in rows).most_common())
    else:
        last = next((i for i in range(len(rows), 0, -1) if rows[i - 1]["move"] != "3e4d+"), 0)
        found = f"深さ{rows[last]['depth']}、{rows[last]['million_nodes']}M局面から最後まで3e4d+が最善" if last < len(rows) else "最後の最善手は" + rows[-1]["move"]
        print("6g8hの後", reduction, found)

print("\n# 自己対局300局で、指した直後に相手の詰みを許した手")
mates = read("allowed-mates.tsv")
unseen = [int(m["score"]) for m in mates if m["score"] != "mated"]
print("計", len(mates), "自分の詰みを読んでいた手", len(mates) - len(unseen), "残り", len(unseen), "うち評価値が−1000を上回る手", sum(s > -1000 for s in unseen))
print("許した側が負けなかった局の手", sum(m["result"] != "loss" for m in mates))

print("\n# Botの10局の中盤")
midgames = read("bot-midgames.tsv")
rates = []
for m in midgames:
    result = [int(m[k]) for k in ("win", "loss", "draw", "limit")]
    rates.append((result[0] + (result[2] + result[3]) / 2) / sum(result))
    low, high = wilson(rates[-1] * sum(result), sum(result))
    print(m["game"], m["plies"], m["in_game"], m["standard"], m["uncorrected"], "、".join(map(str, result)), f"{100 * rates[-1]:.0f}% [{low:.0f}, {high:.0f}]", sep="\t")
half = 2.262 * statistics.stdev(rates) / len(rates) ** 0.5
print("得点率の平均", f"{100 * statistics.mean(rates):.0f}% [{100 * (statistics.mean(rates) - half):.0f}, {100 * (statistics.mean(rates) + half):.0f}]")
for key in ("in_game", "standard", "uncorrected", "gen3", "halfkp_vm", "correction_60", "correction_124", "correction_188"):
    values = [int(m[key]) for m in midgames if m[key] != "-"]
    print(key, "平均", round(statistics.mean(values)), "範囲", min(values), max(values), "局数", len(values))
