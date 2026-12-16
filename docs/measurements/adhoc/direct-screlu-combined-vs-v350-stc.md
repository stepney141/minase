# direct-screlu-combined-vs-v350-stc

## 目的

[補正版の評価関数](../direct-screlu-evaluation/direct-screlu-evaluation-corrected-ltc.md)と[v2.6.0の値に戻した探索係数83項目](../direct-screlu-search-coefficients/direct-screlu-search-coefficients-ltc.md)を組み合わせた候補を、第3世代の評価関数を使う公開版v3.5.0と対戦させた。
持ち時間10秒、1手ごとに0.1秒を加算する条件で、棋力の差と駒の配置を調べた。
レーティング差を推定するため、対局数をあらかじめ200ペアと決め、開始手順の生成には採用の検定で使ったものとは別の乱数シードを用いた。

## コマンドライン

対局の進行と集計には、両エンジンとは別に用意したminase v3.4.0を使った。
この対局実行器のSHA-256は`84647d24cf215c67d4213d7be47c5191b48c8b568d056c7d1cdfd9696cc8effb`である。
両者のコミットを参照できるようにして、主作業ツリーのルートから実行する。`EvalFile`の絶対パスは各自の環境に合わせる。
`compute`は、測定に使った作業機でメモリ使用量を制限するコマンドである。

```bash
set -euo pipefail
test ! -e data/matches/direct-screlu-combined-vs-v350-stc
test ! -e data/matches/direct-screlu-combined-vs-v350-stc.log
compute env CARGO_BUILD_JOBS=4 CARGO_NET_OFFLINE=true taskset -c 0-16 data/strength-20261213/runner-3.4.0/minase match run \
  --run-dir data/matches/direct-screlu-combined-vs-v350-stc --seed 6813016000000 \
  --candidate commit:9275575114332847564f57fbd2fe643dfe6b61b5 \
  --candidate-option EvalFile=/home/stepney141/board-games/minase/data/direct-screlu-evaluation/d7a1edb63e8acab062eb24cc52fb137a610ffc8a94243c7a75f42c89e13f5451.bin \
  --baseline commit:6ba7768bb61be2efd4833bc8707cde1baa047abe \
  --baseline-option EvalFile=/mnt/synology_nas/minase/nnue/nets/415020879b9086772acb168397dfa406a1432350c151f87b635b3f271153d1a9.bin \
  --rules lishogi \
  --each time=10000+100 \
  --concurrency 10 \
  elo --pairs 200 >data/matches/direct-screlu-combined-vs-v350-stc.log 2>&1
compute data/strength-20261213/runner-3.4.0/minase match report --run-dir data/matches/direct-screlu-combined-vs-v350-stc
```

対局実行器が保存した各ペアの記録を使い、次の2つのスクリプトで集計した。
[得点と駒の配置の集計](direct-screlu-combined-vs-v350-stc/fixed.py)には、[駒配置の参照分布](piece-placement-census.md)を用いた。
[思考時間と残り時間の検算](direct-screlu-corrected-vs-v340-threads12/clockrecompute.py)には、同じ対局記録を使った。
両スクリプトの最後の引数は打ち切りを含む総ペア数である。

```bash
src=$PWD/data/worktrees/direct-screlu-search-coefficients/docs/measurements/adhoc
compute python3 -I "$src/direct-screlu-combined-vs-v350-stc/fixed.py" \
  docs/measurements/nnue-outcome-regression/nnue-outcome-regression-fit/placement_distance.py \
  direct-screlu-combined-vs-v350-stc 200
compute python3 -I "$src/direct-screlu-corrected-vs-v340-threads12/clockrecompute.py" \
  direct-screlu-combined-vs-v350-stc 200
```

## エンジン

[補正版](../direct-screlu-evaluation/direct-screlu-evaluation-corrected-ltc.md)は、旧系列の評価関数に序中盤の駒の点数を調整する項を加えたものである。
候補には補正版の重みと採用の判定を通過した探索係数を使った。
基準にはv3.5.0と第3世代の重みを使い、探索係数は第3世代向けに調整された値とした。
両者とも[規則セット](../../rules/chu-shogi.md#第10章ローカルルール)は`lishogi`で、規則コードは`L1,L2,P0,P3,R1,E1,E3`である。

| 役割 | コミット | 実行ファイルのSHA-256 | 重みのSHA-256 |
|---|---|---|---|
| 候補 | `9275575114332847564f57fbd2fe643dfe6b61b5` | `ec9183f1bffe0bfc872e97caa071c3b171fd58c3be8916cdc26ea649f56e9c5d` | `d7a1edb63e8acab062eb24cc52fb137a610ffc8a94243c7a75f42c89e13f5451` |
| 基準 | `6ba7768bb61be2efd4833bc8707cde1baa047abe` | `d345ffc9c9225ed851eb06dca79b168ab448e85298900a06360a629ec21f80cf` | `415020879b9086772acb168397dfa406a1432350c151f87b635b3f271153d1a9` |

## 環境

2026年12月15日にIntel Core Ultra 7 265KF（物理・論理ともに20コア、メモリ30.9 GiB）で測定した。
対局には0〜16番の17コアを割り当て、同時に最大10局を進めた。
両者とも1スレッド、置換表256 MiBとし、相手の手番での先読みと投了を無効にした。
持ち時間を10秒、1手ごとの加算を0.1秒とした。
開始手順の生成に使う乱数の基本シードを`6813016000000`とし、同じ開始手順から先後を入れ替えた2局を1ペアとした。
どちらかの対局が4,096手で打ち切られた場合はそのペアを破棄し、勝敗の集計から除く。

この測定中はほかの対局を行わず、残る17〜19番のコアで終盤の棋譜や思考時間の調査と診断用のビルドを行った。
これらの処理は使用メモリに上限を設けて実行した。
ペアごとに記録した作業機の利用可能なメモリの推定値（Linuxの`MemAvailable`）は、200回の観測で最小15.22 GiBだった。

## 結果

各対局の勝敗を`fixed.py`で数え直すと、ペアの得点分布が`minase match report`の集計と一致した。
勝ちを1点、引き分けを0.5点、負けを0点とし、有効ペアでの候補の総得点をその対局数で割って得点率を求めた。
ペンタノミアル度数は、候補の1ペアの合計得点が0、0.5、1、1.5、2点だったペアの数をこの順に並べたものである。
Eloの95%信頼区間は、ペアを単位に求めた[得点率の区間を換算したもの](../../guides/sprt.md#統計的手続き)である。

エンジン異常のうち拒否着手は、対局実行器が合法と認めた相手の指し手をエンジンが拒んだことを指す。
経過時間は対局実行器が報告した`active_wall_time_ns`を秒に換算した。

| 項目 | 結果 |
|---|---|
| ペア数 | 有効200、破棄0 |
| 候補の勝敗と得点率 | 301勝97敗2分、0.7550 |
| ペンタノミアル度数 | `[10, 0, 77, 2, 111]` |
| レーティング差と95%信頼区間 | +195.5 Elo（+159.1〜+236.3 Elo） |
| エンジン異常 | 不正着手0件、クラッシュ0件、応答タイムアウト0件、時間切れ0件、拒否着手0件 |
| 対局の経過時間 | 2,613.5秒 |

候補の勝敗を先後別にも集計した。

| 候補の手番 | 勝ち | 負け | 引き分け | 得点率 |
|---|---:|---:|---:|---:|
| 先手 | 151 | 48 | 1 | 0.7575 |
| 後手 | 150 | 49 | 1 | 0.7525 |

### 思考時間と探索の深さ

思考時間は対局実行器の計測値で、終局時の残り時間には最後の着手に対する加算も含めた。
各手について最後に完了した反復の深さを手数で表し、深さ1も終わらなかった手を除いて平均した。
予定した時間を目安に止めた手を`soft`、時間切れを避ける上限で止めた手を`hard`とした。

| 役割 | 対局数 | 総思考時間（秒） | 終局時の残り時間の合計（秒） | 1局当たりの残り時間（秒） |
|---|---:|---:|---:|---:|
| 候補 | 400 | 12,669.925 | 445.875 | 1.115 |
| 基準 | 400 | 12,818.460 | 287.140 | 0.718 |

| 役割 | 着手数 | 深さ1未完了 | 平均深さ（手） | 平均思考時間（ミリ秒） | `hard` | `soft` |
|---|---:|---:|---:|---:|---:|---:|
| 候補 | 91,158 | 0 | 16.83 | 138.99 | 776 | 90,382 |
| 基準 | 91,056 | 0 | 14.94 | 140.78 | 1,304 | 89,752 |

### 駒の配置

[評価関数を選んだときの調査](../direct-screlu-evaluation/direct-screlu-evaluation-placement.md)と同じく、開始手順を含む20〜59手、60〜99手、100〜159手の3区間で、20手目から156手目まで4手ごとに成っていない駒の位置を記録した。
駒の持ち主から見た升を使い、王将と玉将は1つの駒種にまとめた。
各駒種の分布を参照先と比べ、出現割合の差の絶対値を全144升で合計して2で割った値を総変動距離とした。
値が大きいほど、対象のエンジンと参照先の駒配置の隔たりが大きい。
参照先には、lishogiでレーティング2,000以上の人間、別の中将棋エンジンHaChu、minaseの強化学習版`c0032`を使った。
参照先3群、3区間、21駒種の計189通りの距離の平均を $M$ とした。
人間を参照先とした63通りの平均も別に求めた。

候補と基準について、参照先との距離を同じ200ペアで比べた。
乱数のシードを1とし、開始手順のペアを単位に復元抽出を1,000回繰り返した。
各回で候補の距離から基準の距離を引き、得られた差の2.5パーセンタイルと97.5パーセンタイルを95%区間の両端とした。
参照先の分布は固定したため、この区間には参照先の標本のばらつきは含まれない。

| 指標 | 候補 | 基準 | 差 | 差の95%区間 |
|---|---:|---:|---:|---:|
| $M$ | 0.3878 | 0.2782 | +0.1096 | +0.1039〜+0.1140 |
| 人間との距離 | 0.3690 | 0.2981 | +0.0709 | +0.0650〜+0.0771 |

互いの着手が配置に影響するため、対戦相手の違いにも注意が要る。
[評価関数の選定時に測った配置の差](../direct-screlu-evaluation/direct-screlu-evaluation-placement.md)は、補正版と第3世代が対戦した棋譜と、第3世代同士が対戦した棋譜から求めた。
今回は互いを相手にした同じ400局での比較なので、測定間の距離の変化を探索係数だけに帰すことはできない。

## 結論

補正版の重みと変更後の探索係数を組み合わせた候補は、公開版v3.5.0に対して先手で151勝、後手で150勝し、400局の得点率は0.7550だった。
この相手と持ち時間での推定レーティング差は+195.5 Eloで、95%信頼区間は+159.1〜+236.3 Eloだった。
一方、人間の上位者との駒配置の距離は候補の方が0.0709大きかった。

評価関数と探索係数の両方が異なるため、この対局だけから個々の変更が棋力にどれだけ寄与したかは分からない。
