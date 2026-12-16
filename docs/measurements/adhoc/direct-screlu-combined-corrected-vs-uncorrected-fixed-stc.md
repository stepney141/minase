# direct-screlu-combined-corrected-vs-uncorrected-fixed-stc

## 目的

v2.6.0と同じ系列の評価関数に、序中盤の駒の点数を補正する項を加えると、短い持ち時間での棋力と駒の配置はどう変わるかを調べた。
補正版と補正前の版の探索係数をそろえ、対局数はあらかじめ200ペアと決めた。

## コマンドライン

対局の進行と集計を担う対局実行器には、両エンジンとは別に用意したminase v3.4.0を使った。
この対局実行器のSHA-256は`84647d24cf215c67d4213d7be47c5191b48c8b568d056c7d1cdfd9696cc8effb`である。
対局実行器は指定したコミットからエンジンをビルドする。

各コミットと`data/matches`を参照できる主作業ツリーのルートから実行する。
コマンド例の`EvalFile`は、手元の重みファイルの絶対パスに置き換える。
`compute`は、測定に使った作業機でメモリ使用量を制限するコマンドである。

```bash
set -euo pipefail
test ! -e data/matches/direct-screlu-combined-corrected-vs-uncorrected-fixed-stc
test ! -e data/matches/direct-screlu-combined-corrected-vs-uncorrected-fixed-stc.log
compute env CARGO_BUILD_JOBS=4 CARGO_NET_OFFLINE=true taskset -c 0-16 data/strength-20261213/runner-3.4.0/minase match run \
  --run-dir data/matches/direct-screlu-combined-corrected-vs-uncorrected-fixed-stc --seed 6813016000000 \
  --candidate commit:9275575114332847564f57fbd2fe643dfe6b61b5 \
  --candidate-option EvalFile=/home/stepney141/board-games/minase/data/direct-screlu-evaluation/d7a1edb63e8acab062eb24cc52fb137a610ffc8a94243c7a75f42c89e13f5451.bin \
  --baseline commit:9275575114332847564f57fbd2fe643dfe6b61b5 \
  --baseline-option EvalFile=/home/stepney141/board-games/minase/data/direct-screlu-evaluation/d45c5cb256bf20f9aa9c5357154eed5296e88c820f2f96edd00423cfdb505264.bin \
  --rules lishogi \
  --each time=10000+100 \
  --concurrency 10 \
  elo --pairs 200 >data/matches/direct-screlu-combined-corrected-vs-uncorrected-fixed-stc.log 2>&1
compute data/strength-20261213/runner-3.4.0/minase match report --run-dir data/matches/direct-screlu-combined-corrected-vs-uncorrected-fixed-stc
```

対局実行器が保存した各ペアの記録を使い、次の2つのスクリプトで集計した。
[得点と駒の配置を集計する`fixed.py`](direct-screlu-combined-vs-v350-stc/fixed.py)の第1引数には、[配置の距離を計算するプログラム](../nnue-outcome-regression/nnue-outcome-regression-fit/placement_distance.py)のパスを指定した。
[`clockrecompute.py`](direct-screlu-corrected-vs-v340-threads12/clockrecompute.py)で思考時間と残り時間を検算し、探索の深さと停止理由を集計した。
どちらのスクリプトにも、最後の2つの引数として測定名と打ち切りを含む総ペア数を渡す。

```bash
src=$PWD/data/worktrees/direct-screlu-search-coefficients/docs/measurements/adhoc
compute python3 -I "$src/direct-screlu-combined-vs-v350-stc/fixed.py" \
  docs/measurements/nnue-outcome-regression/nnue-outcome-regression-fit/placement_distance.py \
  direct-screlu-combined-corrected-vs-uncorrected-fixed-stc 200
compute python3 -I "$src/direct-screlu-corrected-vs-v340-threads12/clockrecompute.py" \
  direct-screlu-combined-corrected-vs-uncorrected-fixed-stc 200
```

## エンジン

[補正版](../direct-screlu-evaluation/direct-screlu-evaluation-corrected-ltc.md)は、旧系列の評価関数に序中盤の駒の点数を補正する項を加えたものである。
両者とも[判定を通過した探索係数](../direct-screlu-search-coefficients/direct-screlu-search-coefficients-ltc.md)を使った。
候補には補正版の重みを、基準には補正前の重みを使った。
両者とも[規則セット](../../rules/chu-shogi.md#第10章ローカルルール)は`lishogi`で、規則コードは`L1,L2,P0,P3,R1,E1,E3`である。

| 役割 | コミット | 実行ファイルのSHA-256 | 重みのSHA-256 |
|---|---|---|---|
| 候補 | `9275575114332847564f57fbd2fe643dfe6b61b5` | `ec9183f1bffe0bfc872e97caa071c3b171fd58c3be8916cdc26ea649f56e9c5d` | `d7a1edb63e8acab062eb24cc52fb137a610ffc8a94243c7a75f42c89e13f5451` |
| 基準 | `9275575114332847564f57fbd2fe643dfe6b61b5` | `ec9183f1bffe0bfc872e97caa071c3b171fd58c3be8916cdc26ea649f56e9c5d` | `d45c5cb256bf20f9aa9c5357154eed5296e88c820f2f96edd00423cfdb505264` |

## 環境

2026年12月15日にIntel Core Ultra 7 265KF（物理・論理ともに20コア、メモリ30.9 GiB）で測定した。
対局には0〜16番の17コアを割り当て、同時に最大10局を進めた。
両者とも1スレッド、置換表（`USI_Hash`）を256 MiBとし、投了と相手の手番での先読みを無効にした。
持ち時間を10秒、1手ごとの加算を0.1秒とした。
開始手順の生成に使う乱数の基本シードを`6813016000000`とし、同じ開始手順から先後を入れ替えた2局を1ペアとした。
どちらかが4,096手で打ち切られた場合は、両局とも勝敗の集計から除いた。

この調査では別の自己対局を並行して実行しなかった。
17〜19番のコアでは終盤の詰みの検証と棋譜の集計を行った。
日本時間の午前7時50分ごろ、別の用途で起動されたminaseが同じ作業機で動作していたため、その前までの成績も別に集計した。

利用できるメモリの推定値をLinuxの`MemAvailable`からペアごとに記録した。
200回の観測で最小11.22 GiBだった。

## 結果

有効199ペアで補正版が290勝103敗5分と勝ち越した。
各対局の勝敗を`fixed.py`で数え直すと、ペアの得点分布が`minase match report`の集計と一致した。
勝ちを1点、引き分けを0.5点、負けを0点とし、有効ペアでの候補の総得点を有効ペアの総対局数で割って得点率を求めた。
ペンタノミアル度数は、候補の1ペアの合計得点が0、0.5、1、1.5、2点だったペアの数をこの順に並べたものである。
ペアを単位に求めた得点率の95%信頼区間を[レーティング差に換算した](../../guides/sprt.md#統計的手続き)。

エンジン異常のうち拒否着手は、対局実行器が合法と認めた相手の指し手をエンジンが拒んだことを指す。
対局の経過時間は、対局実行器が計測した実行時間（`active_wall_time_ns`）を秒に換算した値である。
複数の対局を同時に進めているため、両者の思考時間の総和とは異なる。

| 項目 | 結果 |
|---|---|
| ペア数 | 有効199、破棄1 |
| 候補の勝敗と得点率 | 290勝103敗5分、0.7349 |
| ペンタノミアル度数 | `[13, 2, 75, 3, 106]` |
| レーティング差と95%信頼区間 | +177.1 Elo（+140.5〜+217.8 Elo） |
| エンジン異常 | 不正着手0件、クラッシュ0件、応答タイムアウト0件、時間切れ0件、拒否着手0件 |
| 対局の経過時間 | 2,721.4秒 |

候補の勝敗を先後別にも集計した。

| 候補の手番 | 勝ち | 負け | 引き分け | 得点率 |
|---|---:|---:|---:|---:|
| 先手 | 152 | 45 | 2 | 0.7688 |
| 後手 | 138 | 58 | 3 | 0.7010 |

第114ペアでは第1局が手数上限に達し、第2局は候補が勝った。
第2局の結果はそのままにして、第1局を候補の負けとすると、全200ペアでの得点率は0.7338、候補の勝ちとすると0.7363となる。
これは打ち切りの影響を示す範囲であり、信頼区間ではない。

### 思考時間と探索の深さ

有効ペアでの平均の探索深さは候補が17.44手、基準が17.38手で、差は0.06手だった。
思考時間は対局実行器の計測値で、終局時の残り時間には最後の着手に対する加算も含めた。
探索の深さは、反復深化探索で最後に完了した反復の深さを手数で表したものである。
深さ1の反復も終わらなかった手は平均の計算から除いた。
時間切れを避ける上限で止めた手を`hard`、予定した時間を目安に止めた手を`soft`とした。

#### 有効ペアの時間と深さ

| 役割 | 対局数 | 総思考時間（秒） | 終局時の残り時間の合計（秒） | 1局当たりの残り時間（秒） |
|---|---:|---:|---:|---:|
| 候補 | 398 | 12,934.135 | 487.765 | 1.226 |
| 基準 | 398 | 13,093.311 | 319.089 | 0.802 |

| 役割 | 着手数 | 深さ1未完了 | 平均深さ（手） | 平均思考時間（ミリ秒） | `hard` | `soft` |
|---|---:|---:|---:|---:|---:|---:|
| 候補 | 94,419 | 0 | 17.44 | 136.99 | 547 | 93,872 |
| 基準 | 94,324 | 0 | 17.38 | 138.81 | 1,047 | 93,277 |

#### 破棄ペアの時間と深さ

手数の上限まで続いた局を含むため、有効ペアとは別に集計した。

| 役割 | 対局数 | 総思考時間（秒） | 終局時の残り時間の合計（秒） | 1局当たりの残り時間（秒） |
|---|---:|---:|---:|---:|
| 候補 | 2 | 246.050 | 6.550 | 3.275 |
| 基準 | 2 | 244.423 | 8.177 | 4.088 |

| 役割 | 着手数 | 深さ1未完了 | 平均深さ（手） | 平均思考時間（ミリ秒） | `hard` | `soft` |
|---|---:|---:|---:|---:|---:|---:|
| 候補 | 2,326 | 0 | 25.78 | 105.78 | 2 | 2,324 |
| 基準 | 2,326 | 0 | 26.18 | 105.08 | 7 | 2,319 |

### 駒の配置

対局の序中盤で、候補と基準の駒の配置がそれぞれ人間の上位者や他のエンジンとどれだけ異なるかを調べた。
[評価関数を選んだときの調査](../direct-screlu-evaluation/direct-screlu-evaluation-placement.md)と同じく、開始手順を含めて初期局面から数えた20〜59手、60〜99手、100〜159手の3区間を使った。
20手目から156手目まで4手ごとに成っていない駒の位置を記録した。
駒の持ち主から見た升を使い、王将と玉将は1つの駒種にまとめた。
区間と駒種ごとに分布を参照先と比べ、出現割合の差の絶対値を全144升で合計して2で割った値を総変動距離とした。
値が大きいほど、対象のエンジンと参照先の駒配置の隔たりが大きい。
[駒配置の参照分布](piece-placement-census.md)には、lishogiでレーティング2,000以上の人間、別の中将棋エンジンHaChu、minaseの強化学習版`c0032`を使った。
参照先3群、3区間、21駒種の計189通りの距離の平均を $M$ とした。
人間の上位者の棋譜を参照した63通りに限った平均も求めた。

手数上限に達した局でも序中盤の配置は分かるため、駒配置の比較には全200ペアを使った。
差の区間はブートストラップ法で求めた。
乱数のシードを1とし、開始手順のペアを単位に復元抽出を1,000回繰り返した。
各回で候補の距離から基準の距離を引き、得られた差の2.5パーセンタイルと97.5パーセンタイルを95%区間の両端とした。
差が正なら、候補の駒配置の方が参照先から遠い。
参照先の分布は固定したため、この区間には参照先の標本のばらつきは含まれない。

| 指標 | 候補 | 基準 | 差 | 差の95%区間 |
|---|---:|---:|---:|---:|
| 全189通りの平均距離 $M$ | 0.4349 | 0.4394 | −0.0045 | −0.0092〜−0.0005 |
| 人間の上位者との距離 | 0.4117 | 0.4308 | −0.0191 | −0.0244〜−0.0145 |

差は丸める前の値から求めた。
互いの着手が配置に影響するため、対戦相手や持ち時間が変わると同じ差になるとは限らない。

### 別のminaseが動作する前の集計

作業機の負荷の影響を調べるため、午前7時50分より前に対局実行器が結果を報告した最初の153ペアに限って得点率を再計算した。
`category` はペアの得点の2倍で、打ち切ったペアでは `null` となる。

```bash
compute jq -n '[inputs | select(.pair_number <= 153 and .category != null) | .category] | [length, add, add/(4*length)]' data/matches/direct-screlu-combined-corrected-vs-uncorrected-fixed-stc/pairs/*.json
```

打ち切りの1ペアを除く152ペアでの得点率は0.7385だった。
全期間の有効199ペアでの0.7349とは近いが、後半の47ペアでは開始手順も異なるため、負荷だけの影響は切り分けられない。

## 結論

判定を通過した探索係数で比べると、序中盤の点数を補正した候補は補正前の重みを使った基準に対して先後ともに勝ち越し、推定差は+177.1 Eloだった。
第114ペアで打ち切った1局を負けに数えても、全200ペアでの候補の得点率は0.7338だった。
人間の上位者との駒配置の距離も、補正した候補の方が0.0191小さかった。
