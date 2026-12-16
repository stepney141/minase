# direct-screlu-combined-vs-v350-jcsa-ltc

## 目的

補正版の評価関数と変更後の探索係数を使う候補を、公開版v3.5.0と対戦させた。
[規則を`lishogi`にした対局](direct-screlu-combined-vs-v350-ltc.md)と同じく持ち時間は60秒、1手ごとの加算は0.2秒とし、今回は日本中将棋連盟の規則に基づく`JCSA`を使った。
対局数をあらかじめ200ペアと決め、棋力の差と駒の配置を調べた。

## コマンドライン

対局の進行と集計を担う対局実行器には、両エンジンとは別に用意したminase v3.4.0を使った。
この対局実行器のSHA-256は`84647d24cf215c67d4213d7be47c5191b48c8b568d056c7d1cdfd9696cc8effb`である。
対局実行器は指定したコミットからエンジンをビルドする。

以下は測定時のコマンドである。
各コミットと`data/matches`を参照できる主作業ツリーのルートから実行し、対局実行器の場所と`EvalFile`の絶対パスは手元の環境に合わせる。
`compute`は、測定に使った作業機でメモリ使用量を制限するコマンドである。

```bash
set -euo pipefail
test ! -e data/matches/direct-screlu-combined-vs-v350-jcsa-ltc
test ! -e data/matches/direct-screlu-combined-vs-v350-jcsa-ltc.log
compute env CARGO_BUILD_JOBS=4 CARGO_NET_OFFLINE=true taskset -c 0-16 data/strength-20261213/runner-3.4.0/minase match run \
  --run-dir data/matches/direct-screlu-combined-vs-v350-jcsa-ltc --seed 6813017000000 \
  --candidate commit:9275575114332847564f57fbd2fe643dfe6b61b5 \
  --candidate-option EvalFile=/home/stepney141/board-games/minase/data/direct-screlu-evaluation/d7a1edb63e8acab062eb24cc52fb137a610ffc8a94243c7a75f42c89e13f5451.bin \
  --baseline commit:6ba7768bb61be2efd4833bc8707cde1baa047abe \
  --baseline-option EvalFile=/mnt/synology_nas/minase/nnue/nets/415020879b9086772acb168397dfa406a1432350c151f87b635b3f271153d1a9.bin \
  --rules JCSA \
  --each time=60000+200 \
  --concurrency 10 \
  elo --pairs 200 >data/matches/direct-screlu-combined-vs-v350-jcsa-ltc.log 2>&1
compute data/strength-20261213/runner-3.4.0/minase match report --run-dir data/matches/direct-screlu-combined-vs-v350-jcsa-ltc
```

対局実行器が保存した各ペアの記録を使い、次の2つのスクリプトで集計した。
[得点と駒の配置を集計する`fixed.py`](direct-screlu-combined-vs-v350-stc/fixed.py)の第1引数には、[配置の距離を計算するプログラム](../nnue-outcome-regression/nnue-outcome-regression-fit/placement_distance.py)のパスを指定した。
[`clockrecompute.py`](direct-screlu-corrected-vs-v340-threads12/clockrecompute.py)で思考時間と残り時間を検算し、探索の深さと停止理由を集計した。
`fixed.py`の第2、第3引数と`clockrecompute.py`の第1、第2引数には、測定名と打ち切りを含む総ペア数を順に指定する。

```bash
src=$PWD/data/worktrees/direct-screlu-search-coefficients/docs/measurements/adhoc
compute python3 -I "$src/direct-screlu-combined-vs-v350-stc/fixed.py" \
  docs/measurements/nnue-outcome-regression/nnue-outcome-regression-fit/placement_distance.py \
  direct-screlu-combined-vs-v350-jcsa-ltc 200
compute python3 -I "$src/direct-screlu-corrected-vs-v340-threads12/clockrecompute.py" \
  direct-screlu-combined-vs-v350-jcsa-ltc 200
```

## エンジン

候補には補正版の重みと、[対局で採用を決めたv2.6.0の探索係数](../direct-screlu-search-coefficients/direct-screlu-search-coefficients-ltc.md)を使った。
基準には公開版v3.5.0の探索係数と第3世代の重みを使った。
[補正版](../direct-screlu-evaluation/direct-screlu-evaluation-corrected-ltc.md)は、旧系列の評価関数に序中盤の駒の点数を補正する項を加えたものである。
両者とも[規則セット](../../rules/chu-shogi.md#第10章ローカルルール)は`JCSA`で、規則コードは`L0,P0,R1,E0`である。

| 役割 | コミット | 実行ファイルのSHA-256 | 重みのSHA-256 |
|---|---|---|---|
| 候補 | `9275575114332847564f57fbd2fe643dfe6b61b5` | `ec9183f1bffe0bfc872e97caa071c3b171fd58c3be8916cdc26ea649f56e9c5d` | `d7a1edb63e8acab062eb24cc52fb137a610ffc8a94243c7a75f42c89e13f5451` |
| 基準 | `6ba7768bb61be2efd4833bc8707cde1baa047abe` | `d345ffc9c9225ed851eb06dca79b168ab448e85298900a06360a629ec21f80cf` | `415020879b9086772acb168397dfa406a1432350c151f87b635b3f271153d1a9` |

## 環境

2026年12月15日にIntel Core Ultra 7 265KF（物理・論理ともに20コア、メモリ30.9 GiB）で測定した。
対局には0〜16番の17コアを割り当て、同時に最大10局を進めた。
両者とも1スレッド、置換表（`USI_Hash`）を256 MiBとし、投了と相手の手番での先読みを無効にした。
持ち時間を60秒、1手ごとの加算を0.2秒とした。
開始手順の生成に使う乱数の基本シードを`6813017000000`とし、同じ開始手順から先後を入れ替えた2局を1ペアとした。
どちらかが4,096手で打ち切られた場合は、両局とも勝敗の集計から除いた。

17〜19番のコアでは、別の対局の詰みの検証と、1手に読む局面数を決めて途中の局面から指し継ぐ実験を並行して進めた。
集計用プログラムのビルドも行った。
途中で進捗を表示する端末のプロセスが終了したが、対局実行器とその監視プロセスは動き続け、中断や再開なしで200ペアを終えた。
利用できるメモリの推定値をLinuxの`MemAvailable`からペアごとに記録した。
200回の観測で最小14.51 GiBだった。

## 結果

候補は400局で312勝87敗1分となった。
各対局の勝敗を`fixed.py`で数え直すと、ペアの得点分布が`minase match report`の集計と一致した。
勝ちを1点、引き分けを0.5点、負けを0点とし、有効ペアでの候補の総得点を有効ペアの総対局数で割って得点率を求めた。
ペンタノミアル度数は、候補の1ペアの合計得点が0、0.5、1、1.5、2点だったペアの数をこの順に並べたものである。
ペアを単位に求めた得点率とその95%信頼区間を[レーティング差に換算した](../../guides/sprt.md#統計的手続き)。

エンジン異常のうち拒否着手は、対局実行器が合法と認めた相手の指し手をエンジンが拒んだことを指す。
対局の経過時間は、対局実行器が計測した実行時間（`active_wall_time_ns`）を秒に換算した値である。
複数の対局を同時に進めているため、両者の思考時間の総和とは異なる。

| 項目 | 結果 |
|---|---|
| ペア数 | 有効200、破棄0 |
| 候補の勝敗と得点率 | 312勝87敗1分、0.7813 |
| ペンタノミアル度数 | `[6, 0, 75, 1, 118]` |
| レーティング差と95%信頼区間 | +221.1 Elo（+184.4〜+262.8 Elo） |
| エンジン異常 | 不正着手0件、クラッシュ0件、応答タイムアウト0件、時間切れ0件、拒否着手0件 |
| 対局の経過時間 | 8,521.7秒 |

候補の勝敗を先後別にも集計した。

| 候補の手番 | 勝ち | 負け | 引き分け | 得点率 |
|---|---:|---:|---:|---:|
| 先手 | 158 | 41 | 1 | 0.7925 |
| 後手 | 154 | 46 | 0 | 0.7700 |

### 思考時間と探索の深さ

1手当たりの思考時間は候補が平均441.73ミリ秒、基準が平均448.20ミリ秒で、候補が平均2.10手深く読んだ。
思考時間は対局実行器の計測値で、終局時の残り時間には最後の着手に対する加算も含めた。
探索の深さは、反復深化探索で最後に完了した反復の深さを手数で表したものである。
深さ1の反復も終わらなかった手は平均の計算から除いた。
時間切れを避ける上限で止めた手を`hard`、予定した時間を目安に止めた手を`soft`とした。

| 役割 | 対局数 | 総思考時間（秒） | 終局時の残り時間の合計（秒） | 1局当たりの残り時間（秒） |
|---|---:|---:|---:|---:|
| 候補 | 400 | 41,488.065 | 1,296.335 | 3.241 |
| 基準 | 400 | 42,044.879 | 716.721 | 1.792 |

| 役割 | 着手数 | 深さ1未完了 | 平均深さ（手） | 平均思考時間（ミリ秒） | `hard` | `soft` |
|---|---:|---:|---:|---:|---:|---:|
| 候補 | 93,922 | 0 | 19.80 | 441.73 | 745 | 93,177 |
| 基準 | 93,808 | 0 | 17.70 | 448.20 | 1,234 | 92,574 |

### 駒の配置

対局の序中盤で、候補と基準の駒の配置がそれぞれ人間の上位者や他のエンジンとどれだけ異なるかを調べた。
[評価関数を選んだときの調査](../direct-screlu-evaluation/direct-screlu-evaluation-placement.md)と同じく、開始手順を含めて初期局面から数えた20〜59手、60〜99手、100〜159手の3区間を使った。
20手目から156手目まで4手ごとに成っていない駒の位置を記録した。
どちらの側も持ち主から見て右端を1筋、最下段を1段目とした。
王将と玉将は1つの駒種にまとめ、合わせて21駒種を調べた。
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
| 全189通りの平均距離 $M$ | 0.3851 | 0.2830 | +0.1021 | +0.0969〜+0.1068 |
| 人間の上位者との距離 | 0.3683 | 0.3033 | +0.0651 | +0.0586〜+0.0709 |

差は丸める前の値から求めた。
互いの着手が配置に影響するため、対戦相手や持ち時間が変わると同じ差になるとは限らない。

## 結論

候補の公開版v3.5.0に対するレーティング差は+221.1 Elo、95%信頼区間は+184.4〜+262.8 Eloだった。
人間の上位者との駒配置の距離は、候補が公開版より0.0651大きかった。
同じ持ち時間で[規則を`lishogi`にした対局](direct-screlu-combined-vs-v350-ltc.md)でも、候補から公開版を引いたレーティング差は+225.2 Elo、配置の距離の差は+0.0687だった。
評価関数と探索係数を同時に替えたので、この比較だけではどちらの変更がどれだけ影響したかは分からない。
