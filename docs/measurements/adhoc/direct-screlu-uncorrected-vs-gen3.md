# direct-screlu-uncorrected-vs-gen3

## 目的

旧系列の評価関数が、序中盤の点数を補正する前の重みでも第3世代に勝ち越せるかどうかを調べた。
[通常対局に採用した補正版](../../adr/archive/use-the-selected-direct-network-for-play-and-search-comparisons.md)は、この重みのうち駒の種類と位置に応じた序中盤の点数を調整したものである。
[補正版と第3世代の対局](../direct-screlu-evaluation/direct-screlu-evaluation-placement-corrected.md)と同じ200ペアの開始手順を使い、両者の駒配置が人間の上位者やほかのエンジンの分布からどれだけ離れているかも比較した。

## コマンドライン

対局の進行と集計を担う対局実行器には、両エンジンとは別に用意したminase v3.4.0を使った。
この対局実行器のSHA-256は`84647d24cf215c67d4213d7be47c5191b48c8b568d056c7d1cdfd9696cc8effb`である。
対局実行器は指定したコミットからエンジンをビルドする。

以下は`data/matches`のあるリポジトリ本体のルートから実行する。
`EvalFile`には手元の重みファイルの絶対パスを、集計コマンドの`src`にはスクリプトを置いたディレクトリを指定する。
`compute`は、測定に使った作業機でメモリ使用量を制限するコマンドである。

```bash
set -euo pipefail
test ! -e data/matches/direct-screlu-uncorrected-vs-gen3
test ! -e data/matches/direct-screlu-uncorrected-vs-gen3.log
compute env CARGO_BUILD_JOBS=4 CARGO_NET_OFFLINE=true taskset -c 0-16 data/strength-20261213/runner-3.4.0/minase match run \
  --run-dir data/matches/direct-screlu-uncorrected-vs-gen3 --seed 6813004000000 \
  --candidate commit:e057548780ba86738fd1c25bcd67ab24b49b7430 \
  --candidate-option EvalFile=/home/stepney141/board-games/minase/data/direct-screlu-evaluation/d45c5cb256bf20f9aa9c5357154eed5296e88c820f2f96edd00423cfdb505264.bin \
  --baseline commit:e057548780ba86738fd1c25bcd67ab24b49b7430 \
  --baseline-option EvalFile=/mnt/synology_nas/minase/nnue/nets/415020879b9086772acb168397dfa406a1432350c151f87b635b3f271153d1a9.bin \
  --rules lishogi \
  --each time=10000+100 \
  --concurrency 10 \
  elo --pairs 200 >data/matches/direct-screlu-uncorrected-vs-gen3.log 2>&1
compute data/strength-20261213/runner-3.4.0/minase match report --run-dir data/matches/direct-screlu-uncorrected-vs-gen3
```

対局実行器が保存した各ペアの記録を使い、次の2つのスクリプトで集計した。
測定間で集計方法をそろえるため、他の比較対局と同じ2本のスクリプトを使った。
[得点と駒の配置を集計する`fixed.py`](direct-screlu-combined-vs-v350-stc/fixed.py)の第1引数には、[配置の距離を計算するプログラム](../nnue-outcome-regression/nnue-outcome-regression-fit/placement_distance.py)のパスを指定した。
[`clockrecompute.py`](direct-screlu-corrected-vs-v340-threads12/clockrecompute.py)で思考時間と残り時間を検算し、探索の深さと停止理由を集計した。
どちらのスクリプトにも、最後の2つの引数として測定名と打ち切りを含む総ペア数を渡す。

```bash
src=$PWD/data/worktrees/direct-screlu-search-coefficients/docs/measurements/adhoc
compute python3 -I "$src/direct-screlu-combined-vs-v350-stc/fixed.py" \
  docs/measurements/nnue-outcome-regression/nnue-outcome-regression-fit/placement_distance.py \
  direct-screlu-uncorrected-vs-gen3 200
compute python3 -I "$src/direct-screlu-corrected-vs-v340-threads12/clockrecompute.py" \
  direct-screlu-uncorrected-vs-gen3 200
```

## エンジン

両者の探索係数は[評価関数を選んだとき](../direct-screlu-evaluation/direct-screlu-evaluation-corrected-ltc.md)の値にそろえた。
これは[探索係数83項目を変更する前](../direct-screlu-search-coefficients/direct-screlu-search-coefficients-ltc.md)の設定である。
候補には[補正前の重み](direct-screlu-uncorrected.md)を、基準には第3世代の重みを使った。
両者とも[規則セット](../../rules/chu-shogi.md#第10章ローカルルール)は`lishogi`で、規則コードは`L1,L2,P0,P3,R1,E1,E3`である。

| 役割 | コミット | 実行ファイルのSHA-256 | 重みのSHA-256 |
|---|---|---|---|
| 候補 | `e057548780ba86738fd1c25bcd67ab24b49b7430` | `7c96519496e3dcb0e87c269a28eed76d7557aac361a9f237085c9eae6373f24d` | `d45c5cb256bf20f9aa9c5357154eed5296e88c820f2f96edd00423cfdb505264` |
| 基準 | `e057548780ba86738fd1c25bcd67ab24b49b7430` | `7c96519496e3dcb0e87c269a28eed76d7557aac361a9f237085c9eae6373f24d` | `415020879b9086772acb168397dfa406a1432350c151f87b635b3f271153d1a9` |

## 環境

2026年12月15日にIntel Core Ultra 7 265KF（物理・論理ともに20コア、メモリ30.9 GiB）で測定した。
対局には0〜16番の17コアを割り当て、同時に最大10局を進めた。
両者とも1スレッドで、置換表（`USI_Hash`）を256 MiBとし、投了と相手の手番での先読みを無効にした。
持ち時間を10秒、1手ごとの加算を0.1秒とした。
初期局面から何手か進める開始手順を乱数で生成した。
乱数の基本シードを`6813004000000`とし、同じ開始手順から先後を入れ替えた2局を1ペアとした。
ペアの2局のうちどちらかが開始手順を含めて4,096手で打ち切られた場合は、両局とも勝敗の集計から除く。

この調査で持ち時間を設定して実行したのは今回の比較対局だけである。
17〜19番のコアでは、詰みの検証と棋譜の集計に加え、別の調査のビルドも並行して進んだ。
利用できるメモリの推定値をLinuxの`MemAvailable`からペアごとに記録した。
200回の観測で最小14.15 GiBだった。

## 結果

補正前の版は先手で114勝、後手で115勝し、両方で勝ち越した。
各対局の勝敗を`fixed.py`で数え直すと、ペアの得点分布が`minase match report`の集計と一致した。
勝ちを1点、引き分けを0.5点、負けを0点とし、有効ペアでの候補の総得点を有効ペアの総対局数で割って得点率を求めた。
ペンタノミアル度数は、候補の1ペアの合計得点が0、0.5、1、1.5、2点だったペアの数をこの順に並べたものである。
ペアを単位に求めた得点率の95%信頼区間を[レーティング差に換算した](../../guides/sprt.md#統計的手続き)。

エンジン異常のうち拒否着手は、対局実行器が合法と認めた相手の指し手をエンジンが拒んだことを指す。
対局の経過時間は、対局実行器が計測した実行時間（`active_wall_time_ns`）を秒に換算した値である。
複数の対局を同時に進めているため、両者の思考時間の総和とは異なる。

| 項目 | 結果 |
|---|---|
| ペア数 | 有効200、破棄0 |
| 候補の勝敗と得点率 | 229勝170敗1分、0.5738 |
| ペンタノミアル度数 | `[33, 0, 104, 1, 62]` |
| レーティング差と95%信頼区間 | +51.6 Elo（+18.8〜+85.4 Elo） |
| エンジン異常 | 不正着手0件、クラッシュ0件、応答タイムアウト0件、時間切れ0件、拒否着手0件 |
| 対局の経過時間 | 2,618.3秒 |

候補の勝敗を先後別にも集計した。

| 候補の手番 | 勝ち | 負け | 引き分け | 得点率 |
|---|---:|---:|---:|---:|
| 先手 | 114 | 85 | 1 | 0.5725 |
| 後手 | 115 | 85 | 0 | 0.5750 |

### 思考時間と探索の深さ

開始手順を除く着手の平均探索深さは、候補が15.36手、基準が15.21手だった。
思考時間は対局実行器の計測値で、終局時の残り時間には最後の着手に対する加算も含めた。
探索の深さは、反復深化探索で最後に完了した反復の深さを手数で表したものである。
深さ1の反復も終わらなかった手は平均の計算から除いた。
対局記録の停止理由（`stop_reason`）のうち、時間切れを避ける上限で止めた手を`hard`、予定した時間を目安に止めた手を`soft`とした。

| 役割 | 対局数 | 総思考時間（秒） | 終局時の残り時間の合計（秒） | 1局当たりの残り時間（秒） |
|---|---:|---:|---:|---:|
| 候補 | 400 | 12,857.240 | 384.760 | 0.962 |
| 基準 | 400 | 12,829.241 | 409.759 | 1.024 |

| 役割 | 着手数 | 深さ1未完了 | 平均深さ（手） | 平均思考時間（ミリ秒） | `hard` | `soft` |
|---|---:|---:|---:|---:|---:|---:|
| 候補 | 92,420 | 0 | 15.36 | 139.12 | 1,333 | 91,087 |
| 基準 | 92,390 | 0 | 15.21 | 138.86 | 913 | 91,477 |

### 駒の配置

対局の序中盤で、候補と基準の駒の配置がそれぞれ人間の上位者や他のエンジンとどれだけ異なるかを調べた。
[評価関数を選んだときの調査](../direct-screlu-evaluation/direct-screlu-evaluation-placement.md)と同じく、開始手順を含めて初期局面から数えた20〜59手、60〜99手、100〜159手の3区間を使った。
20手目から156手目まで4手ごとに成っていない駒の位置を記録した。
後手の駒は盤を180度回転させて先手と同じ向きにそろえ、王将と玉将は1つの駒種にまとめた。
区間と駒種ごとに分布を参照先と比べ、出現割合の差の絶対値を全144升で合計して2で割った値を総変動距離とした。
値が大きいほど、対象のエンジンと参照先の駒配置の隔たりが大きい。
[駒配置の参照分布](piece-placement-census.md)には、lishogiでレーティング2,000以上の人間、別の中将棋エンジンHaChu、minaseの強化学習版`c0032`を使った。
参照先3群、3区間、21駒種の計189通りの距離の平均を $M$ とした。
人間の上位者の棋譜を参照した63通りに限った平均も求めた。

候補と基準について、参照先との距離を同じ200ペアで比べた。
差の区間はブートストラップ法で求めた。
乱数のシードを1とし、開始手順のペアを単位に復元抽出を1,000回繰り返した。
各回で候補の距離から基準の距離を引き、得られた差の2.5パーセンタイルと97.5パーセンタイルを95%区間の両端とした。
差が正なら、候補の駒配置の方が参照先から遠い。
参照先の分布は固定したため、この区間には参照先の標本のばらつきは含まれない。

| 指標 | 候補 | 基準 | 差 | 差の95%区間 |
|---|---:|---:|---:|---:|
| 全189通りの平均距離 $M$ | 0.4003 | 0.2756 | +0.1247 | +0.1189〜+0.1302 |
| 人間の上位者との距離 | 0.3940 | 0.2976 | +0.0964 | +0.0904〜+0.1033 |

差は丸める前の値から求めた。
この差は両者が直接対局した盤面から求めたため、対戦相手や持ち時間が変わると同じ差になるとは限らない。

## 結論

補正前の旧系列の評価関数は、第3世代に対して229勝170敗1分で、推定差は+51.6 Eloだった。
一方、駒配置の分布と人間の上位者の分布との距離は、第3世代より0.0964大きかった。
[補正版が同じ相手と対局したとき](../direct-screlu-evaluation/direct-screlu-evaluation-placement-corrected.md)の得点率は0.6038で、今回の0.5738を上回った。
[補正版と補正前の版の直接対局](direct-screlu-corrected-vs-uncorrected.md)では、補正版の得点率は0.7249だった。
第3世代を共通の相手としたときの得点率の差は3.0ポイントで、補正版が直接対局で得点率0.5を上回った幅は22.5ポイントだった。
補正の効果を見積もる際には、どの相手と対戦したかを区別する必要がある。
