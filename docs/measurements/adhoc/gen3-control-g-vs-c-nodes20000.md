# 学習率の比較と同じ200通りの開始手順で当時の第3世代と補正版を比べる

## 目的

[学習率の下げ方と重みの選び方を比べた対局](direct-screlu-gen3-checkpoint-games.md)と同じ相手、同じ開始手順で、当時の第3世代の得点率を調べた。
候補のGは、[当時の第3世代](../nnue-generation-iteration/nnue-generation-iteration-gen3-training.md)の重みである。
[標準レシピv4](../../adr/train-the-nnue-for-four-epochs-decaying-the-learning-rate-to-the-end-and-export-the-last-network.md)に合わせて学習率を約4周で下げ切り、乱数の種を1として学習した。
基準のCは、旧系列の評価関数で[学習後に序中盤の駒位置表を補正した重み](../../adr/archive/use-the-selected-direct-network-for-play-and-search-comparisons.md)である。

評価関数の差を調べるため、探索の仕方を決める係数は両者とも第3世代向けに調整した値にそろえた。

探索速度の影響を抑えるため、両者とも1手の探索を2万ノードまでとした。

## コマンドライン

`data/matches`と`data/strength-20261213`がある主作業ツリーのルート（この記録を置く作業ツリーの外）で実行する。
下のコマンドのパスは測定機での配置に合わせてある。別の場所に保存した場合は実行ファイルと重みのパスを読み替える。
`EvalFile`には「エンジン」節に記したSHA-256と一致する重みファイルのパスを指定する。

対局実行器には、対局用エンジンとは別に用意したminase 3.4.0を使った。
両者のエンジンを起動し、対局を進めて結果を集計する。
この対局実行器のSHA-256は`84647d24cf215c67d4213d7be47c5191b48c8b568d056c7d1cdfd9696cc8effb`である。
対局実行器は、指定のコミットから両者のエンジンを最大4並列でオフラインビルドする。

測定機では`compute`コマンドでメモリ使用量を制限し、`taskset`で使用するコアを指定した。
同時に進める対局数の上限は`--concurrency`で指定する。

新たに対局するときは、先頭から実行する。
`test`で保存先が未使用であることを確かめ、`match run`の最終出力でペアごとの得点分布、棋力差とその95%信頼区間、異常件数を確認する。

保存済みの対局を集計する場合は、次の手順のうち`dir=`の行から下だけを実行する。
`jq`で`summary.json`の実経過時間を秒に換算し、`pairs` の記録のうち集計対象のペアに限って候補の勝ち、負け、引き分けを数える。
対局記録全体を読む2つ目の`jq`は、測定機のメモリ制限の下で実行した。

```bash
set -euo pipefail
test ! -e data/matches/gen3-control-g-vs-c-nodes20000
compute env CARGO_BUILD_JOBS=4 CARGO_NET_OFFLINE=true taskset -c 12-18 data/strength-20261213/runner-3.4.0/minase match run \
  --run-dir data/matches/gen3-control-g-vs-c-nodes20000 --seed 6831000000000 \
  --candidate commit:e057548780ba86738fd1c25bcd67ab24b49b7430 \
  --candidate-option EvalFile="$PWD/data/strength-20261213/resume-20261214/recipe-comparisons/415020879b9086772acb168397dfa406a1432350c151f87b635b3f271153d1a9.bin" \
  --baseline commit:e057548780ba86738fd1c25bcd67ab24b49b7430 \
  --baseline-option EvalFile="$PWD/data/strength-20261213/resume-20261214/recipe-comparisons/d7a1edb63e8acab062eb24cc52fb137a610ffc8a94243c7a75f42c89e13f5451.bin" \
  --rules lishogi \
  --each nodes=20000 \
  --concurrency 7 \
  elo --pairs 200
dir=data/matches/gen3-control-g-vs-c-nodes20000
jq -er '.active_wall_time_ns / 1000000000' "$dir/summary.json"
compute jq -r '
  select(.category != null) | .games[] |
  if .termination.kind == "adjudicated_draw" then "draw"
  elif .termination.kind != "adjudicated_win" then error("unexpected termination")
  elif .termination.winner == .candidate_color then "win"
  else "loss" end
' "$dir"/pairs/*.json | sort | uniq -c
```

## エンジン

両者ともコミット`e057548780ba86738fd1c25bcd67ab24b49b7430`を使い、評価関数の重みだけを替えた。
Gには、[世代間の比較](direct-screlu-generation-matches.md#エンジン)と同じく、この版で読み込めるように入力特徴量の名前を`P`から`A`に変更した重みを使った。
[変換したのは](direct-screlu-generation-matches/ages.py)特徴量名と、ネットワーク全体と入力の変換層の構造を示す2つのハッシュである。学習で得た数値は変えていない。
両者の実行ファイルは同一で、SHA-256は`7c96519496e3dcb0e87c269a28eed76d7557aac361a9f237085c9eae6373f24d`である。

| 役割 | 評価関数 | 重みのSHA-256 |
|---|---|---|
| 候補 | 第3世代（G） | `415020879b9086772acb168397dfa406a1432350c151f87b635b3f271153d1a9` |
| 基準 | 補正版（C） | `d7a1edb63e8acab062eb24cc52fb137a610ffc8a94243c7a75f42c89e13f5451` |

両エンジンと対局実行器で用いた[規則セット](../../rules/chu-shogi.md#第10章ローカルルール)は`lishogi`で、規則コードは`L1,L2,P0,P3,R1,E1,E3`である。
両エンジンとも1スレッドで、置換表（`USI_Hash`）には256 MiBを割り当てた。
投了と相手の手番中の先読みは無効にし、4,096手に達しない限り規則上の終局まで指した。
コマンドで省略した設定も含め、`--run-dir`で指定した保存先の`manifest.json`で確認した。

## 環境

2026年12月18日にIntel Core Ultra 7 265KF（物理・論理ともに20コア、メモリ30.9 GiB）で測定した。
対局には論理CPU 12〜18を割り当て、同時に最大7局を進めた。
ほかの測定と並行したため、開始時の空きメモリに応じて同時に進める対局数の上限を決めた。
同じ計算資源を使うほかの測定の影響を受けるため、対局実行器の経過時間は記録にとどめ、探索速度の比較には使わない。

開始手順の生成に使う乱数の種を`6831000000000`とし、初期局面から無作為に8〜12手進めた。
同じ開始手順で先後を入れ替えた2局を1ペアとした。
対局数を先に決め、途中の成績にかかわらず200ペア、計400局を指した。
先後の対局数をそろえるため、4,096手で打ち切った局があれば同じペアの2局を集計から除いた。

## 結果

候補の勝ちを1点、引き分けを0.5点、負けを0点とし、有効なペアごとに2局の平均得点を求めた。
同じ開始手順から指した2局の結果には相関があり得るため、ペアの平均得点を観測単位として得点率と95%信頼区間を求め、得点率と区間の両端をそれぞれ[棋力差に換算した](../../guides/sprt.md#統計的手続き)。
棋力差の単位はEloで、正の値は候補が強いことを示す。

表のペンタノミアル度数は、候補の2局の合計得点が0点、0.5点、1点、1.5点、2点だったペアの数をこの順に並べたものである。

| 項目 | 結果 |
|---|---|
| ペア数 | 有効200（400局）、破棄0 |
| 候補の成績 | 152勝247敗1分、得点率38.13% |
| ペンタノミアル度数 | `[64, 1, 118, 0, 17]` |
| 棋力差と95%信頼区間 | −84.1 Elo（−115.0〜−54.5 Elo） |
| [エンジン異常](../../guides/sprt.md#異常時の裁定) | 不正着手、クラッシュ、応答タイムアウト、時間切れ、拒否着手はいずれも0件 |
| 対局実行器の経過時間（並行した時間は1回だけ計上） | 823.6秒 |

第23ペア第1局では、Gが次の5手で深さ1の探索を終える前に2万ノードに達した。
開始手順を含めて277手目の `11i11h`、281手目の `4i4h`、285手目の `3i3h`、287手目の `1i1h`、291手目の `7h7g` である。
いずれも深さ1を読み終えたときの評価値は得られなかったが、Gは合法手を返した。この局はCが王駒を取って勝ち、集計に含めた。

## 結論

Cを基準にすると、Gの棋力差は−84.1 Eloと推定された。
95%信頼区間の上限も0を下回り、この条件では補正版のCが勝ち越した。
