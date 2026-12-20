"""2手順の順位を、どちらを選んだときに得点が高かったかと照合する。"""

import json
import runpy
import sys
from pathlib import Path
from statistics import NormalDist, mean

if not __debug__:
    raise RuntimeError("Pythonの検査を有効にして実行すること")
cfg = runpy.run_path(str(Path(__file__).with_name("rate.py")))
api = runpy.run_path(str(cfg["BASE"] / "direct-screlu-path-ranking/compare.py"))
outcomes = api["outcomes"](cfg["SOURCE"], cfg["GAMES"])
sample = [
    (item["idx"], item["network"])
    for item, _ in cfg["SOURCE"]["endpoints"](cfg["GAMES"])
]
states, choices, moves = [], {}, {}

for name in cfg["ARCHIVE"] | cfg["NETS"]:
    path = Path(sys.argv[1]) / (name + ".jsonl")
    rows = [json.loads(line) for line in path.read_bytes().splitlines()]
    assert [(r["idx"], r["path"]) for r in rows] == sample
    if not states:
        states = [r["state"] for r in rows]
    assert states == [r["state"] for r in rows]
    moves[name] = [r["search"]["best"] for r in rows]
    for method, value in [
        ("static", lambda r: r["static"]),
        ("search", api["ranking"]),
    ]:
        signs = [
            api["select"](value(c), value(g))
            for g, c in zip(rows[::2], rows[1::2], strict=True)
        ]
        choices[name, method] = signs
        print(
            name,
            method,
            "G/tie/C",
            [signs.count(i) for i in (-1, 0, 1)],
            file=sys.stderr,
        )


def pieces(state):
    board = state.split()[4]
    count = sum(c.isalpha() for c in board)
    # 初期配置の獅子と、麒麟が成った獅子をそれぞれ数える。
    return count, (
        board.count("N") + board.count("+O"),
        board.count("n") + board.count("+o"),
    )


branches = list(zip(map(pieces, states[::2]), map(pieces, states[1::2]), strict=True))
same_count = [(g, c) for (n, g), (m, c) in branches if n == m]
print(
    "同じ駒数の局数と、そのうち獅子の枚数が違う局数",
    len(same_count),
    sum(g != c for g, c in same_count),
    file=sys.stderr,
)
print(
    "双方に獅子が1枚ずつ残る手順と1枚も残らない手順に分かれたときの駒数",
    [(n, m) for (n, g), (m, c) in branches if {g, c} == {(0, 0), (1, 1)}],
    file=sys.stderr,
)


def game_scores(diff):
    # 指し継ぎ役ごとの得点の変化を求め、両者の平均と差を分ける。
    gains = []
    deltas = []
    for sign, scores in zip(diff, outcomes, strict=True):
        s = {key: 0.5 if value is None else value for key, value in scores.items()}
        g = sign * (s["CG"] - s["GG"]) / 2
        c = sign * (s["CC"] - s["GC"]) / 2
        gains.append((g + c) / 2)
        deltas.append(g - c)
    pairs = [(x + y) / 2 for x, y in zip(deltas[::2], deltas[1::2], strict=True)]
    interval = api["interval"](pairs, NormalDist().inv_cdf(1 - 0.025 / tests))
    return gains, (mean(pairs), *interval)


tests = 2 * 2 * len(cfg["COMPARISONS"])  # 静的評価と探索後について、平均と差を調べる。
print(
    "comparison\tmethod\tchanged_move\treversals\tG\tC\taverage\tlow\thigh\tcutoff_low\tcutoff_high"
    "\tG-C\tG-C_low\tG-C_high"
    "\tchanged_choice\timproved\tworsened\tpoints_gained\tpoints_lost"
)
for a, b in cfg["COMPARISONS"]:
    changed = sum(x != y for x, y in zip(moves[a], moves[b], strict=True))
    for method in ("static", "search"):
        diff = [
            x - y for x, y in zip(choices[a, method], choices[b, method], strict=True)
        ]
        reversals = sum(abs(d) == 2 for d in diff)
        effect = api["effect"](diff, outcomes, tests)
        avg = effect["both"]
        gains, interaction = game_scores(diff)
        assert mean(gains) == avg["mean"]
        better = [x for x in gains if x > 0]
        worse = [x for x in gains if x < 0]
        values = [
            effect["G"]["mean"],
            effect["C"]["mean"],
            avg["mean"],
            *avg["adjusted"],
            *avg["bounds"],
            *interaction,
        ]
        print(
            f"{a}-{b}",
            method,
            changed if method == "search" else "na",
            reversals,
            *(f"{v * 100:+.2f}" for v in values),
            sum(d != 0 for d in diff),
            len(better),
            len(worse),
            sum(better),
            -sum(worse),
            sep="\t",
        )
