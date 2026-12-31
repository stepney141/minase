#!/usr/bin/env python3
"""逐次検定で候補が先へ進むときに、対局では負け越している割合を数える。

使い方: python3 count.py

得点の分布、検定の条件、乱数の種、および対局を生成する順序は、../gsprt-gate-pass-rates/simulate.py と同じにする。
このため、「進む」の列は、そのスクリプトの出力と一致する。
"""

import sys
from pathlib import Path

import numpy as np

sys.dont_write_bytecode = True
sys.path.insert(0, str(Path(__file__).resolve().parents[1] / 'gsprt-gate-pass-rates'))
from simulate import BLOCK, BOUND, DIFFERENCES, FIRST_LOOK, HYPOTHESES, MAX_PAIRS, RUNS, SCORES, distribution, score


def count(random, elo0, elo1, difference):
    """先へ進んだ割合と、そのうち止まった時点の得点率が50%未満だった割合を、全体に対する値で返す。"""
    s0, s1 = score(elo0), score(elo1)
    pairs = np.arange(1, MAX_PAIRS + 1)
    passed = losing = 0
    for _ in range(RUNS // BLOCK):
        x = random.choice(SCORES, size=(BLOCK, MAX_PAIRS), p=distribution(difference))
        points = np.cumsum(x, 1)
        mean = points / pairs
        variance = np.maximum(np.cumsum(x * x, 1) / pairs - mean ** 2, 1e-3)
        ratio = pairs * (s1 - s0) * (2 * mean - s0 - s1) / (2 * variance)
        crossed = np.abs(ratio) >= BOUND
        crossed[:, :FIRST_LOOK - 1] = False
        stop = np.where(crossed.any(1), crossed.argmax(1), MAX_PAIRS - 1)
        row = np.arange(BLOCK)
        advance = ratio[row, stop] >= 0
        passed += int(advance.sum())
        # 得点は0.25の倍数の和なので、半分との比較に丸め誤差は入らない。
        losing += int((advance & (2 * points[row, stop] < stop + 1)).sum())
    return passed / RUNS, losing / RUNS


def main():
    random = np.random.default_rng(20261231)
    print('仮説', '真の差', '進む', '負け越したまま進む', '得点率50%以上で進む', sep='\t')
    for elo0, elo1 in HYPOTHESES[:2]:
        for difference in DIFFERENCES:
            passed, losing = count(random, elo0, elo1, difference)
            print(f'{elo0}と{elo1}', difference, f'{passed:.1%}', f'{losing:.1%}', f'{passed - losing:.1%}', sep='\t')
        print(f'{elo0}と{elo1}', '上限で進む得点率', f'{(score(elo0) + score(elo1)) / 2:.2%}', sep='\t')


if __name__ == '__main__':
    main()
