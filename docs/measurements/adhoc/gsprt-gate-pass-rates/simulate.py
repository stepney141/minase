#!/usr/bin/env python3
"""短い持ち時間の逐次検定（GSPRT）で、真の棋力差ごとに候補が先へ進む割合と、判定までのペア数を模擬する。

使い方: python3 simulate.py

1ペアの得点の分布は、互角に近かった過去の対局のペンタノミアル度数を、平均が真の棋力差に合うように
指数で傾けて作る。対数尤度比は、ペアの得点の平均と標本分散を使う正規近似で求める。
境界を越えた時点で止め、上限の3,000ペアに達したら、対数尤度比が0以上のときに進むとみなす。
"""

import math

import numpy as np

# docs/measurements/adhoc/direct-screlu-fixed-jf-vs-horse-integrated-round1-stc.md の度数
PENTANOMIAL = np.array([44, 4, 100, 1, 48])
SCORES = np.array([0, 0.25, 0.5, 0.75, 1])
BOUND = math.log(0.95 / 0.05)
MAX_PAIRS, FIRST_LOOK, RUNS, BLOCK = 3000, 20, 20000, 1000
HYPOTHESES = ((-20, 0), (-10, 0), (0, 10))
DIFFERENCES = (-30, -20, -15, -10, -5, 0, 5, 10)


def score(elo):
    return 1 / (1 + 10 ** (-elo / 400))


def distribution(elo):
    """ペアの得点の平均が真の棋力差に等しくなる分布を、二分法で求める。"""
    low, high = -20.0, 20.0
    for _ in range(80):
        middle = (low + high) / 2
        weights = PENTANOMIAL * np.exp(middle * SCORES)
        if weights @ SCORES / weights.sum() < score(elo):
            low = middle
        else:
            high = middle
    return weights / weights.sum()


def simulate(random, elo0, elo1, difference):
    """先へ進んだ割合と、判定までの平均のペア数を返す。"""
    s0, s1 = score(elo0), score(elo1)
    pairs = np.arange(1, MAX_PAIRS + 1)
    passed = total = 0
    for _ in range(RUNS // BLOCK):
        x = random.choice(SCORES, size=(BLOCK, MAX_PAIRS), p=distribution(difference))
        mean = np.cumsum(x, 1) / pairs
        variance = np.maximum(np.cumsum(x * x, 1) / pairs - mean ** 2, 1e-3)
        ratio = pairs * (s1 - s0) * (2 * mean - s0 - s1) / (2 * variance)
        crossed = np.abs(ratio) >= BOUND
        crossed[:, :FIRST_LOOK - 1] = False
        stop = np.where(crossed.any(1), crossed.argmax(1), MAX_PAIRS - 1)
        passed += int((ratio[np.arange(BLOCK), stop] >= 0).sum())
        total += int((stop + 1).sum())
    return passed / RUNS, total / RUNS


def main():
    random = np.random.default_rng(20261231)
    print('仮説', '真の差', '進む割合', '平均ペア数', sep='\t')
    for elo0, elo1 in HYPOTHESES:
        for difference in DIFFERENCES:
            rate, pairs = simulate(random, elo0, elo1, difference)
            print(f'{elo0}と{elo1}', difference, f'{rate:.1%}', round(pairs), sep='\t')
    mean = PENTANOMIAL @ SCORES / PENTANOMIAL.sum()
    variance = PENTANOMIAL @ (SCORES - mean) ** 2 / PENTANOMIAL.sum()
    slope = math.log(10) / 400 / 4
    print('1ペアの得点の分散', f'{variance:.4f}')
    print('固定ペア数', '標準誤差', *(f'真の差{d}' for d in DIFFERENCES), sep='\t')
    for fixed in (200, 400, 800):
        error = math.sqrt(variance / fixed) / slope
        rates = (0.5 * (1 + math.erf(d / error / math.sqrt(2))) for d in DIFFERENCES)
        print(fixed, f'{error:.1f}', *(f'{rate:.0%}' for rate in rates), sep='\t')


if __name__ == '__main__':
    main()
