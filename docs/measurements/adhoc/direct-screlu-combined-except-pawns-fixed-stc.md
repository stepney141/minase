# direct-screlu-combined-except-pawns-fixed-stc

## 目的

[駒種別の調査](direct-screlu-correction-by-piece.md)では、序中盤の駒の位置の点数を補正すると、自分の歩兵や仲人を盤上から取り除いたときにかえって評価値が上がる局面が増えた。
そこで、[通常対局に採用した補正版](../direct-screlu-evaluation/direct-screlu-evaluation-corrected-ltc.md)を基準に、歩兵と仲人の補正だけを外すと短い持ち時間で棋力と駒の配置がどう変わるかを調べた。
逐次検定とは別に、対局数をあらかじめ200ペアと決めた。

## コマンドライン

対局の進行と集計には、両エンジンとは別に用意したminase v3.4.0を使った。
この対局実行器のSHA-256は`84647d24cf215c67d4213d7be47c5191b48c8b568d056c7d1cdfd9696cc8effb`である。
対局実行器は指定したコミットからエンジンをビルドする。各コミットを参照できる主作業ツリーのルートから実行する。
`EvalFile`には、各環境での重みファイルの絶対パスを指定する。
`compute`は、測定に使った作業機でメモリ使用量を制限するコマンドである。

```bash
set -euo pipefail
test ! -e data/matches/direct-screlu-combined-except-pawns-fixed-stc
test ! -e data/matches/direct-screlu-combined-except-pawns-fixed-stc.log
compute env CARGO_BUILD_JOBS=4 CARGO_NET_OFFLINE=true taskset -c 0-16 data/strength-20261213/runner-3.4.0/minase match run \
  --run-dir data/matches/direct-screlu-combined-except-pawns-fixed-stc --seed 6813016000000 \
  --candidate commit:9275575114332847564f57fbd2fe643dfe6b61b5 \
  --candidate-option EvalFile=/home/stepney141/board-games/minase/data/direct-screlu-evaluation/11b61aa3a833795f924844be464b80aa26ac35296f5f440174ccda53aa3a7f5c.bin \
  --baseline commit:9275575114332847564f57fbd2fe643dfe6b61b5 \
  --baseline-option EvalFile=/home/stepney141/board-games/minase/data/direct-screlu-evaluation/d7a1edb63e8acab062eb24cc52fb137a610ffc8a94243c7a75f42c89e13f5451.bin \
  --rules lishogi \
  --each time=10000+100 \
  --concurrency 10 \
  elo --pairs 200 >data/matches/direct-screlu-combined-except-pawns-fixed-stc.log 2>&1
compute data/strength-20261213/runner-3.4.0/minase match report --run-dir data/matches/direct-screlu-combined-except-pawns-fixed-stc
```

対局実行器が保存した各ペアの記録を使い、次の2つのスクリプトで集計した。
[得点と駒の配置を集計するスクリプト](direct-screlu-combined-vs-v350-stc/fixed.py)には、[配置の距離を計算するプログラム](../nnue-outcome-regression/nnue-outcome-regression-fit/placement_distance.py)を第1引数に指定した。
もう1本で[思考時間と残り時間を検算し、探索の深さと停止理由を集計した](direct-screlu-corrected-vs-v340-threads12/clockrecompute.py)。
両スクリプトの最後の引数は打ち切りを含む総ペア数である。

```bash
src=$PWD/data/worktrees/direct-screlu-search-coefficients/docs/measurements/adhoc
compute python3 -I "$src/direct-screlu-combined-vs-v350-stc/fixed.py" \
  docs/measurements/nnue-outcome-regression/nnue-outcome-regression-fit/placement_distance.py \
  direct-screlu-combined-except-pawns-fixed-stc 200
compute python3 -I "$src/direct-screlu-corrected-vs-v340-threads12/clockrecompute.py" \
  direct-screlu-combined-except-pawns-fixed-stc 200
```

## エンジン

[補正版](../direct-screlu-evaluation/direct-screlu-evaluation-corrected-ltc.md)は、旧系列の評価関数に序中盤の駒の点数を調整する項を加えたものである。
両者とも[判定を通過した探索係数](../direct-screlu-search-coefficients/direct-screlu-search-coefficients-ltc.md)を使った。
候補には[歩兵と仲人を除いて補正した重み](direct-screlu-correction-by-piece.md)を、基準には補正版の重みを使った。
両者とも[規則セット](../../rules/chu-shogi.md#第10章ローカルルール)は`lishogi`で、規則コードは`L1,L2,P0,P3,R1,E1,E3`である。

| 役割 | コミット | 実行ファイルのSHA-256 | 重みのSHA-256 |
|---|---|---|---|
| 候補 | `9275575114332847564f57fbd2fe643dfe6b61b5` | `ec9183f1bffe0bfc872e97caa071c3b171fd58c3be8916cdc26ea649f56e9c5d` | `11b61aa3a833795f924844be464b80aa26ac35296f5f440174ccda53aa3a7f5c` |
| 基準 | `9275575114332847564f57fbd2fe643dfe6b61b5` | `ec9183f1bffe0bfc872e97caa071c3b171fd58c3be8916cdc26ea649f56e9c5d` | `d7a1edb63e8acab062eb24cc52fb137a610ffc8a94243c7a75f42c89e13f5451` |

## 環境

2026年12月15日にIntel Core Ultra 7 265KF（物理・論理ともに20コア、メモリ30.9 GiB）で測定した。
対局には0〜16番の17コアを割り当て、同時に最大10局を進めた。
両者とも1スレッド、置換表256 MiBとし、相手の手番での先読みと投了を無効にした。
持ち時間を10秒、1手ごとの加算を0.1秒とした。
開始手順の生成に使う乱数の基本シードを`6813016000000`とし、同じ開始手順から先後を入れ替えた2局を1ペアとした。
どちらかの対局が4,096手で打ち切られた場合はそのペアを破棄し、勝敗の集計から除く。

別の対局は並行して実行しなかった。
別の調査で17〜19番のコアを使って詰みの再調査、棋譜の再探索と駒配置の集計を行い、各処理の使用メモリに上限を設けた。
ペアごとに記録した作業機の利用可能なメモリの推定値（Linuxの`MemAvailable`）は、200回の観測で最小15.57 GiBだった。

## 結果

各対局の勝敗を`fixed.py`で数え直すと、ペアの得点分布が`minase match report`の集計と一致した。
勝ちを1点、引き分けを0.5点、負けを0点とし、有効ペアでの候補の総得点を有効ペアの総対局数で割って得点率を求めた。
ペンタノミアル度数は、候補の1ペアの合計得点が0、0.5、1、1.5、2点だったペアの数をこの順に並べたものである。
Eloの95%信頼区間は、ペアを単位に求めた[得点率の区間を換算したもの](../../guides/sprt.md#統計的手続き)である。

エンジン異常のうち拒否着手は、対局実行器が合法と認めた相手の指し手をエンジンが拒んだことを指す。
経過時間は対局実行器が報告した`active_wall_time_ns`を秒に換算した。

| 項目 | 結果 |
|---|---|
| ペア数 | 有効198、破棄2 |
| 候補の勝敗と得点率 | 206勝180敗10分、0.5328 |
| ペンタノミアル度数 | `[28, 6, 118, 4, 42]` |
| レーティング差と95%信頼区間 | +22.8 Elo（−6.3〜+52.3 Elo） |
| エンジン異常 | 不正着手0件、クラッシュ0件、応答タイムアウト0件、時間切れ0件、拒否着手0件 |
| 対局の経過時間 | 2,923.2秒 |

候補の勝敗を先後別にも集計した。

| 候補の手番 | 勝ち | 負け | 引き分け | 得点率 |
|---|---:|---:|---:|---:|
| 先手 | 107 | 84 | 7 | 0.5581 |
| 後手 | 99 | 96 | 3 | 0.5076 |

破棄した第119ペアと第175ペアの計4局のうち、4,096手で打ち切った2局だけに結果を仮定した。
残る2局はどちらも候補が勝った。
打ち切りをすべて候補の負けとすると、全200ペアでの得点率は0.5325、すべて候補の勝ちとすると0.5375となる。
これは打ち切りの影響を示す範囲であり、信頼区間ではない。

### 思考時間と探索の深さ

思考時間は対局実行器の計測値で、終局時の残り時間には最後の着手に対する加算も含めた。
各手について最後に完了した反復の深さを手数で表し、深さ1も終わらなかった手を除いて平均した。
時間切れを避ける上限で止めた手を`hard`、予定した時間を目安に止めた手を`soft`とした。

#### 有効ペアの時間と深さ

平均思考時間は候補が135.59ミリ秒、基準が135.89ミリ秒で、候補の方が平均で0.49手深くまで読んだ。

| 役割 | 対局数 | 総思考時間（秒） | 終局時の残り時間の合計（秒） | 1局当たりの残り時間（秒） |
|---|---:|---:|---:|---:|
| 候補 | 396 | 13,348.083 | 456.017 | 1.152 |
| 基準 | 396 | 13,374.923 | 427.777 | 1.080 |

| 役割 | 着手数 | 深さ1未完了 | 平均深さ（手） | 平均思考時間（ミリ秒） | `hard` | `soft` |
|---|---:|---:|---:|---:|---:|---:|
| 候補 | 98,441 | 0 | 18.48 | 135.59 | 546 | 97,895 |
| 基準 | 98,427 | 0 | 17.99 | 135.89 | 670 | 97,757 |

#### 破棄ペアの時間と深さ

| 役割 | 対局数 | 総思考時間（秒） | 終局時の残り時間の合計（秒） | 1局当たりの残り時間（秒） |
|---|---:|---:|---:|---:|
| 候補 | 4 | 479.229 | 16.271 | 4.068 |
| 基準 | 4 | 483.683 | 11.817 | 2.954 |

| 役割 | 着手数 | 深さ1未完了 | 平均深さ（手） | 平均思考時間（ミリ秒） | `hard` | `soft` |
|---|---:|---:|---:|---:|---:|---:|
| 候補 | 4,555 | 0 | 28.78 | 105.21 | 5 | 4,550 |
| 基準 | 4,555 | 0 | 27.97 | 106.19 | 27 | 4,528 |

### 駒の配置

[評価関数を選んだときの調査](../direct-screlu-evaluation/direct-screlu-evaluation-placement.md)と同じく、開始手順を含む20〜59手、60〜99手、100〜159手の3区間で、20手目から156手目まで4手ごとに成っていない駒の位置を記録した。
駒の持ち主から見た升を使い、王将と玉将は1つの駒種にまとめた。
各駒種の分布を参照先と比べ、出現割合の差の絶対値を全144升で合計して2で割った値を総変動距離とした。
値が大きいほど、対象のエンジンと参照先の駒配置の隔たりが大きい。
[駒配置の参照分布](piece-placement-census.md)には、lishogiでレーティング2,000以上の人間、別の中将棋エンジンHaChu、minaseの強化学習版`c0032`を使った。
参照先3群、3区間、21駒種の計189通りの距離の平均を $M$ とした。
人間を参照先とした63通りの平均も別に求めた。

候補と基準について、参照先との距離を同じ200ペアで比べた。手数上限に達した局を含むペアも、配置の比較には含めた。
乱数のシードを1とし、開始手順のペアを単位に復元抽出を1,000回繰り返した。
各回で候補の距離から基準の距離を引き、得られた差の2.5パーセンタイルと97.5パーセンタイルを95%区間の両端とした。
参照先の分布は固定したため、この区間には参照先の標本のばらつきは含まれない。

| 指標 | 候補 | 基準 | 差 | 差の95%区間 |
|---|---:|---:|---:|---:|
| $M$ | 0.4707 | 0.4574 | +0.0132 | +0.0101〜+0.0166 |
| 人間との距離 | 0.4534 | 0.4335 | +0.0199 | +0.0166〜+0.0244 |

差は丸める前の値から求めた。
互いの着手が配置に影響するため、この差は今回の組み合わせと持ち時間での結果である。

## 結論

判定を通過した探索係数を使い、歩兵と仲人の補正だけを外すと、補正版との対局では得点率が0.5328だった。
推定差は+22.8 Eloで、95%信頼区間は−6.3〜+52.3 Eloだった。
打ち切り2局をどちらも候補の負けとしても得点率は0.5を上回るが、標本のばらつきを考えると優劣は定まらない。

人間の上位者との駒配置の距離は、補正を外した候補の方が0.0199大きかった。
この比較は短い持ち時間での診断であるため、通常対局に補正版を採用した[長時間の判定](../direct-screlu-evaluation/direct-screlu-evaluation-corrected-ltc.md)は変更しない。
