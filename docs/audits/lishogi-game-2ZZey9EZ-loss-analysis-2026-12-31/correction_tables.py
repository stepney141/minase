#!/usr/bin/env python3
"""補正量を変えた重みの比較について、対象の局面の選び方を確かめ、本文に載せた集計値を出力する。

使い方: correction_tables.py [<記録のディレクトリ>]
"""

import sys
from collections import Counter, defaultdict
from pathlib import Path
from statistics import mean, median, quantiles, stdev

from correction_strength import GAMES, table

WHERE = Path(sys.argv[1]) if len(sys.argv) > 1 else Path(__file__).parent
POINTS = {"win": 1, "draw": 0.5, "limit": 0.5, "loss": 0}
SELECTED = 48
# 自由度ごとのt分布の97.5%点
T975 = {4: 2.776, 5: 2.571, 6: 2.447, 7: 2.365, 8: 2.306, 9: 2.262}


def centipawns(score):
    return int(score) if "mate" not in score else (-30000 if "-" in score else 30000)


def interval(values):
    """局面ごとの値の平均と、元の対局をクラスターとする95%信頼区間。単位はパーセントポイント。"""
    center, sums = mean(values.values()), Counter()
    for (game, _), value in values.items():
        sums[game] += value - center
    clusters = len(sums)
    error = (clusters / (clusters - 1) * sum(s * s for s in sums.values())) ** 0.5 / len(values)
    half = T975[clusters - 1] * error
    return f"{100 * center:+.1f} [{100 * (center - half):+.1f}, {100 * (center + half):+.1f}]"


def record(results):
    total = Counter(results)
    rate = mean(POINTS[r] for r in results)
    return f"{'、'.join(str(total[k]) for k in ('win', 'loss', 'draw', 'limit'))}\t{100 * rate:.1f}%"


choices, scores = defaultdict(dict), defaultdict(dict)
for r in table(WHERE / "correction-choices.tsv"):
    choices[r["game"], int(r["ply"])][r["net"]] = r["move"]
    scores[r["net"]][r["game"], int(r["ply"])] = r["score"]
values = defaultdict(dict)
for r in table(WHERE / "correction-values.tsv"):
    values[r["game"], int(r["ply"])][r["net"], r["move"]] = centipawns(r["score"])

split = [p for p, c in choices.items() if c["standard"] != c["uncorrected"]]
print("# 1倍と0倍の重みが選んだ手")
print("局面数", len(choices), "手が分かれた局面", len(split), f"{100 * len(split) / len(choices):.0f}%")
for net in ("standard", "uncorrected"):
    other = sum(c[net] != GAMES[game][1][ply - 1] for (game, ply), c in choices.items())
    level = [int(s) for p, s in scores[net].items() if "mate" not in scores["standard"][p] + scores["uncorrected"][p]]
    print(net, "対局中の手と異なる局面", other, f"{100 * other / len(choices):.0f}%", "評価値の平均", f"{mean(level):+.0f}", f"（{len(level)}局面）")


def preference(position, net, other):
    """重み<net>が、自分の手を重み<other>の手より高く見る差。"""
    view, move = values[position], choices[position]
    return view[net, move[net]] - view[net, move[other]]


def gap(position):
    """2つの重みがそれぞれ自分の手を相手の手より高く見る差の、小さいほう。"""
    return min(preference(position, "standard", "uncorrected"), preference(position, "uncorrected", "standard"))


for net, other in (("standard", "uncorrected"), ("uncorrected", "standard")):
    views = [preference(p, net, other) for p in split]
    low, *_, high = quantiles(views, n=10)
    print(net, "が自分の手を高く見る差の中央値", median(views), "10%点", f"{low:.0f}", "90%点", f"{high:.0f}", "負の局面", sum(v < 0 for v in views))
ranked = sorted(split, key=lambda p: (-gap(p), p))
chosen = ranked[:SELECTED]
print("互いに自分の手を高く見る局面", sum(gap(p) > 0 for p in split), f"上位{SELECTED}局面の差", gap(chosen[-1]), "〜", gap(chosen[0]), "中央値", median(map(gap, chosen)))
print("対局ごとの局面数", dict(Counter(game for game, _ in chosen)))

first, rest = defaultdict(list), defaultdict(list)
for r in table(WHERE / "correction-playouts.tsv"):
    position = r["game"], int(r["ply"])
    if r["part"] == "first-move":
        first[position, r["move"], r["opponent"]].append(r["result"])
    else:
        rest[position, r["own"]].append(r["result"])

if {p for p, _, _ in first} != set(chosen):
    raise ValueError("the first-move playouts do not cover exactly the selected positions")
print("\n# 1手だけを替えた指し継ぎ（minaseから見た勝ち、負け、引き分け、打ち切りと得点率）")
print("局数", sum(map(len, first.values())), "1手と相手の組あたり", sorted({len(v) for v in first.values()}))
half_same = Counter(
    "1倍と同じ" if choices[p]["half"] == choices[p]["standard"] else "0倍と同じ" if choices[p]["half"] == choices[p]["uncorrected"] else "別の手"
    for p in chosen
)
print("0.5倍の手", dict(half_same))
opponents = sorted({o for _, _, o in first})
rate = {key: mean(POINTS[r] for r in results) for key, results in first.items()}
for group in [[o] for o in opponents] + [opponents]:
    print("相手", "と".join(group))
    for net in ("standard", "half", "uncorrected"):
        print(f"  {net}の手", record([r for p in chosen for o in group for r in first[p, choices[p][net], o]]), sep="\t")
    for net in ("half", "uncorrected"):
        difference = {p: mean(rate[p, choices[p][net], o] - rate[p, choices[p]["standard"], o] for o in group) for p in chosen}
        print(f"  {net}の手 − standardの手", interval(difference), sep="\t")


def whole_games(results):
    """終局まで重みを替えた指し継ぎの成績と、1倍の重みとの差。得点率は開始局面ごとの得点率の平均とする。"""
    starts = sorted({p for p, _ in results})
    print("局数", sum(map(len, results.values())), "開始局面", len(starts), "1つの重みと局面あたり", sorted({len(v) for v in results.values()}))
    rates = {}
    for net in ("standard", "half", "uncorrected"):
        total = Counter(r for p in starts for r in results[p, net])
        rates[net] = {p: mean(POINTS[r] for r in results[p, net]) for p in starts}
        print(f"  {net}", "、".join(str(total[k]) for k in ("win", "loss", "draw", "limit")), f"{100 * mean(rates[net].values()):.1f}%", sep="\t")
    differences = {net: {p: rates[net][p] - rates["standard"][p] for p in starts} for net in ("half", "uncorrected")}
    for net, difference in differences.items():
        by_game = defaultdict(list)
        for (game, _), value in difference.items():
            by_game[game].append(value)
        half = 1.96 * stdev(difference.values()) / len(starts) ** 0.5
        alone = f"局面を独立とみなした区間 [{100 * (mean(difference.values()) - half):+.1f}, {100 * (mean(difference.values()) + half):+.1f}]"
        print(f"  {net} − standard", interval(difference), alone, {g: round(100 * mean(v), 1) for g, v in by_game.items()}, sep="\t")
    return differences


print("\n# 終局まで重みを替えた指し継ぎ（相手は第3世代、1手1.5万〜2.5万局面）")
shallow = whole_games(rest)

print("\n# 探索量を増やした確認（相手は第3世代、1手12万〜24万局面）")
rounds = defaultdict(dict)
for r in table(WHERE / "correction-playouts-deep.tsv"):
    rounds[r["game"], int(r["ply"]), r["round"]][r["own"]] = r["result"]
complete = defaultdict(list)
for (game, ply, _), results in rounds.items():
    if len(results) == 3:
        for net, result in results.items():
            complete[(game, ply), net].append(result)
deep = whole_games(complete)
for net in ("half", "uncorrected"):
    print(f"  探索量を増やしたときの変化（{net} − standard）", interval({p: deep[net][p] - shallow[net][p] for p in deep[net]}), sep="\t")
