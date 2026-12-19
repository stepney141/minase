# 龍馬の補正量をそろえた版での時間配分と探索の深さ

## 目的

未成の龍馬の補正量を全升でそろえた版について、時間配分の係数をv2.6.0の値に戻したときに、序盤から終盤までの時間の使い方がどう変わったかを調べる。
また、長い持ち時間でも時間配分を変える余地があるかを、変更前の版で調べる。

## コマンドライン

[短時間の対局](../adhoc/direct-screlu-clock-parameters-mean-horse-legacy-search-stc.md)と[長時間の対局](../adhoc/direct-screlu-after-shortest-scaling-vs-master-ltc.md)で保存した記録を使う。
`data/matches`に両方の記録があるリポジトリのルートで実行する。`src`には本書を含む作業ツリーのルートを指定する。
測定機では`compute`でメモリを制限し、`taskset`で集計に使うコアを指定した。

```bash
set -euo pipefail
src="$PWD/data/worktrees/direct-screlu-time-allocation"
compute taskset -c 19 nice -n 19 python3 -I -B - "$src" <<'PY'
import json
import statistics
import sys
from collections import Counter, defaultdict
from pathlib import Path

sys.path.insert(0, str(Path(sys.argv[1]) / "scripts/match"))
from clock_profile import PLY_BANDS, band_label, band_of, budgets

for name, seed, base, inc in [
    ("direct-screlu-clock-parameters-mean-horse-legacy-search-stc", 6814880000000, 10000, 100),
    ("direct-screlu-after-shortest-scaling-vs-master-ltc", 6813200000000, 60000, 200),
]:
    folder = Path("data/matches", name)
    manifest = json.loads((folder / "manifest.json").read_bytes())
    clock = manifest["candidate"]["limit"]
    assert manifest["seed"] == seed and clock == manifest["baseline"]["limit"]
    assert (clock["base_ms"], clock["increment_ms"], clock["byoyomi_ms"]) == (base, inc, 0)
    paths = sorted((folder / "pairs").glob("*.json"))
    assert len(paths) == 200
    samples = defaultdict(list)
    total = [[0, 0] for _ in range(10)]
    valid = 0
    for number, path in enumerate(paths, 1):
        pair = json.loads(path.read_bytes())
        assert pair["pair_number"] == number
        if pair["category"] is None:
            continue
        valid += 1
        assert [g["candidate_color"] for g in pair["games"]] == ["black", "white"]
        for game in pair["games"]:
            left = {color: base * budgets.NS_PER_MS for color in budgets.COLORS}
            for ply, turn in enumerate(game["turns"], len(pair["opening"]["moves"])):
                side = turn["side"]
                role = int(side != game["candidate_color"])
                elapsed = turn["think_time_ns"]
                assert side == ("black", "white")[ply % 2] and 0 <= elapsed <= left[side]
                depth = turn["evaluation"]["depth"]
                assert 1 <= depth <= 256
                samples[band_of(ply), role].append((depth, left[side], elapsed, turn["stop_reason"]))
                total[(number - 1) // 20][role] += elapsed
                left[side] += inc * budgets.NS_PER_MS - elapsed
    print(name, valid, [round(a / b, 5) for a, b in total])
    for band in PLY_BANDS:
        for role in (0, 1):
            depth, left, elapsed, stops = zip(*samples[band, role], strict=True)
            print(band_label(band), role, len(depth), statistics.mean(depth),
                  statistics.median(left) / 1e9, statistics.median(elapsed) / 1e6, dict(Counter(stops)))
PY
```

各手番の残り時間は、最初の持ち時間に、その側が指すたびに1手分の加算を足して実際の思考時間を引き、ナノ秒単位で求めた。
[時計の集計に使う区分](../../../scripts/match/clock_profile.py)に合わせて、開始手順を含む通算手数で分けた。
開始手順の最中の手は集計しない。出力の`0-50`は1〜50手目に対応する。

## エンジン

短時間の対局では、コミット`e0575487`で未成の龍馬の補正量をそろえた重みを使い、探索係数83項目を両側ともv2.6.0の値にそろえた。
時間配分の17項目に、候補はv2.6.0の値、基準は第3世代の評価関数に合わせて調整した値を使った。
長時間の対局では、候補は同じ重みと探索係数を使ったコミット`5365730e`、基準は第3世代の重みと探索係数を使ったコミット`7ca23a13`だった。
長時間の対局では両者とも第3世代用の時間配分を使ったため、両者の差から時間配分の効果を見積もることはできない。

両対局とも規則は`lishogi`、1スレッド、置換表は256 MiB、先読みなしだった。
短時間は10秒に1手0.1秒加算、長時間は60秒に1手0.2秒加算である。
対局ごとの重みの照合値とビルド手順、得点率とその区間、勝敗、異常件数は上記の測定記録にある。

## 環境

2026年12月18日に、作業機`whitebase`でPython 3.14.10を使い、19番のコアで集計した。
CPUはIntel Core Ultra 7 265KFで、物理20コア、論理20コアである。
0〜16番のコアで探索量を固定した別の対局、18番で重みの補正量の推定、19番で実行ファイルのビルドが進んでいた。
集計には3.478秒かかった。対局にかかった時間は各測定記録にある。

## 結果

先後を入れ替えた2局を1ペアとし、手数上限4,096手で打ち切った局を含むペアを除いた。
短時間では200ペアから3ペアを除いた197ペア、長時間では200ペアから1ペアを除いた199ペアを集計した。
残り時間は着手前の中央値、思考時間はその手で使った時間の中央値である。
右端の3列は、時間の目安に基づく停止、打ち切り上限での停止、深さの制限に達した停止の各回数である。

各条件の200ペアをペア番号順に20ペアずつに区切り、各組の有効ペアだけで候補の総思考時間を基準の総思考時間で割った。
短時間の10組では95.9〜98.6%、長時間の10組では97.7〜99.4%だった。

### 短時間の対局

0がv2.6.0の時間配分、1が第3世代用の配分である。

| 通算手数 | 側 | 着手数 | 平均深さ（手） | 残り時間（秒） | 思考時間（ミリ秒） | 目安 | 上限 | 深さ制限 |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| 1〜50 | 0 | 7,815 | 18.92 | 10.017 | 71.53 | 7,815 | 0 | 0 |
| 1〜50 | 1 | 7,815 | 19.29 | 9.769 | 101.18 | 7,815 | 0 | 0 |
| 51〜100 | 0 | 9,800 | 17.39 | 10.230 | 71.61 | 9,800 | 0 | 0 |
| 51〜100 | 1 | 9,800 | 17.80 | 9.279 | 101.63 | 9,800 | 0 | 0 |
| 101〜150 | 0 | 9,777 | 18.10 | 10.351 | 80.94 | 9,777 | 0 | 0 |
| 101〜150 | 1 | 9,777 | 18.47 | 8.561 | 111.02 | 9,777 | 0 | 0 |
| 151〜200 | 0 | 9,762 | 18.60 | 10.187 | 81.94 | 9,762 | 0 | 0 |
| 151〜200 | 1 | 9,762 | 18.91 | 7.544 | 121.36 | 9,758 | 4 | 0 |
| 201〜300 | 0 | 19,265 | 18.21 | 8.924 | 111.23 | 19,255 | 10 | 0 |
| 201〜300 | 1 | 19,267 | 17.89 | 5.086 | 121.71 | 19,254 | 13 | 0 |
| 301〜400 | 0 | 17,789 | 18.01 | 5.037 | 121.56 | 17,727 | 62 | 0 |
| 301〜400 | 1 | 17,783 | 16.83 | 2.528 | 101.83 | 17,682 | 101 | 0 |
| 401〜 | 0 | 25,883 | 21.58 | 2.041 | 81.24 | 25,520 | 361 | 2 |
| 401〜 | 1 | 25,868 | 20.83 | 1.389 | 81.44 | 25,622 | 246 | 0 |

### 長時間の対局

0が龍馬の補正量をそろえた版、1が第3世代の版である。時間配分はどちらも第3世代用である。

| 通算手数 | 側 | 着手数 | 平均深さ（手） | 残り時間（秒） | 思考時間（ミリ秒） | 目安 | 上限 | 深さ制限 |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| 1〜50 | 0 | 7,910 | 23.46 | 57.764 | 383.40 | 7,910 | 0 | 0 |
| 1〜50 | 1 | 7,909 | 19.96 | 57.693 | 363.53 | 7,909 | 0 | 0 |
| 51〜100 | 0 | 9,875 | 22.14 | 49.784 | 453.77 | 9,871 | 4 | 0 |
| 51〜100 | 1 | 9,875 | 19.52 | 50.592 | 445.55 | 9,870 | 5 | 0 |
| 101〜150 | 0 | 9,875 | 21.62 | 38.106 | 494.13 | 9,867 | 8 | 0 |
| 101〜150 | 1 | 9,875 | 19.31 | 38.718 | 505.99 | 9,865 | 10 | 0 |
| 151〜200 | 0 | 9,875 | 21.21 | 25.773 | 496.24 | 9,858 | 17 | 0 |
| 151〜200 | 1 | 9,875 | 19.03 | 25.167 | 486.70 | 9,846 | 29 | 0 |
| 201〜300 | 0 | 19,431 | 19.68 | 9.596 | 342.47 | 19,386 | 45 | 0 |
| 201〜300 | 1 | 19,426 | 17.75 | 9.538 | 342.81 | 19,322 | 104 | 0 |
| 301〜400 | 0 | 17,492 | 17.80 | 2.340 | 192.87 | 17,330 | 162 | 0 |
| 301〜400 | 1 | 17,461 | 16.08 | 1.955 | 211.60 | 17,133 | 328 | 0 |
| 401〜 | 0 | 17,321 | 16.98 | 1.154 | 162.90 | 16,895 | 422 | 4 |
| 401〜 | 1 | 17,255 | 15.32 | 0.978 | 182.23 | 16,628 | 627 | 0 |

## 結論

短時間の対局では、v2.6.0の時間配分を使うと、200手目までの4区分では平均で0.3〜0.4手浅く、301〜400手目では1.2手深く読んだ。
後者の区分では着手前の残り時間の中央値が2.528秒から5.037秒に増えた。
一方、全手数帯の合計で打ち切り上限に達した回数は364回から433回に増えた。

長時間の対局で龍馬の補正量をそろえた側は、301〜400手目には残り時間の中央値が2.340秒まで減っていた。
前半の時間を後半に回す余地はあるが、長時間でも勝ちやすくなるかはこの記録からは分からない。
