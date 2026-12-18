# 評価値を約11点下げた第3世代と元の第3世代を直接対局させる

## 目的

[当時の第3世代](../nnue-generation-iteration/nnue-generation-iteration-gen3-training.md)の重みをGとする。整数化による評価値のずれを減らすと得点率も上がるかを調べた。
Gの最終層の定数項だけを変えた候補GM11と、基準のGを直接対局させた。

第3世代の評価値は[重みを整数に変換したとき](direct-screlu-gen3-validation.md)に、検証用の129,181局面で手番側から見て平均10.51点高くなった。
GM11では、出力を11で割る前に足す定数を224から103に下げた。定数の差は121で、除数の11倍である。割り算の結果を0に向かって切り捨てるため、評価値が上下限に達しない局面では10点か11点下がる。
探索係数は両者とも[第3世代向けに調整した値](direct-screlu-tuning-transfer.md)にそろえた。

探索速度の影響を抑えるため、両者とも1手の探索を2万ノードまでとした。

## コマンドライン

`data/matches`と`data/strength-20261213`がある作業ツリーのルートで実行する。
下のコマンドのパスは測定機での配置に合わせてある。別の場所に保存した場合は実行ファイルと重みのパスを読み替える。
`EvalFile`には「エンジン」節に記したSHA-256と一致する重みファイルのパスを指定する。

対局の実行と集計にはminase 3.4.0を使った。
この対局実行器のSHA-256は`84647d24cf215c67d4213d7be47c5191b48c8b568d056c7d1cdfd9696cc8effb`である。
両者のエンジンは、対局実行器が指定のコミットから最大4並列でオフラインビルドする。
測定機では`compute`でメモリ使用量を制限し、`taskset`で使用するコアを指定した。
同時に進める対局数の上限は`--concurrency`で指定する。

新たに対局するときは、`test`で保存先が未使用であることを確かめる。
ペアごとの得点分布、棋力差、95%信頼区間と異常件数は`match run`の最終出力で確認する。
保存済みの対局を集計するときは、`dir=`の行から実行する。
`jq`で`summary.json`の実経過時間を秒に換算し、`pairs` の記録のうち、2局とも終局したペア（`.category != null`）に限って候補の勝ち、負け、引き分けを数える。

```bash
set -euo pipefail
test ! -e data/matches/gen3-output-minus11-vs-gen3-nodes20000
compute env CARGO_BUILD_JOBS=4 CARGO_NET_OFFLINE=true taskset -c 12-18 data/strength-20261213/runner-3.4.0/minase match run \
  --run-dir data/matches/gen3-output-minus11-vs-gen3-nodes20000 --seed 6813004000000 \
  --candidate commit:e057548780ba86738fd1c25bcd67ab24b49b7430 \
  --candidate-option EvalFile="$PWD/data/strength-20261213/resume-20261214/gen3-offset/6e5d11c5ffe71e65e4a88c5c873a68823156a8fabd6d792779a9012d2fa295d0.bin" \
  --baseline commit:e057548780ba86738fd1c25bcd67ab24b49b7430 \
  --baseline-option EvalFile="$PWD/data/strength-20261213/resume-20261214/recipe-comparisons/415020879b9086772acb168397dfa406a1432350c151f87b635b3f271153d1a9.bin" \
  --rules lishogi \
  --each nodes=20000 \
  --concurrency 7 \
  elo --pairs 200
dir=data/matches/gen3-output-minus11-vs-gen3-nodes20000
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
両エンジンの実行ファイルのSHA-256は`7c96519496e3dcb0e87c269a28eed76d7557aac361a9f237085c9eae6373f24d`である。

| 役割 | 評価関数 | 重みのSHA-256 |
|---|---|---|
| 候補 | 第3世代の出力を約11点下げた重み（GM11） | `6e5d11c5ffe71e65e4a88c5c873a68823156a8fabd6d792779a9012d2fa295d0` |
| 基準 | 当時の第3世代（G） | `415020879b9086772acb168397dfa406a1432350c151f87b635b3f271153d1a9` |

両エンジンと対局実行器で用いた[規則セット](../../rules/chu-shogi.md#第10章ローカルルール)は`lishogi`で、規則コードは`L1,L2,P0,P3,R1,E1,E3`である。
両エンジンとも1スレッドで、置換表（`USI_Hash`）には256 MiBを割り当てた。
相手の手番中の先読みと投了は無効にし、4,096手に達しない限り規則上の終局まで指した。
これらの設定は対局の保存先にある`manifest.json`で確認した。

## 環境

2026年12月18日にIntel Core Ultra 7 265KF（物理・論理ともに20コア、メモリ30.9 GiB）で測定した。
対局には論理CPU 12〜18を割り当て、同時に最大7局を進めた。
ほかの測定と並行したため、対局実行器の経過時間は記録にとどめ、探索速度の比較には使わない。

開始手順の生成に使う乱数の種を`6813004000000`とし、初期局面から無作為に8〜12手進めた。
同じ開始手順で先後を入れ替えた2局を1ペアとした。
途中の成績にかかわらず200ペア、計400局を指した。
先後の対局数をそろえるため、4,096手で打ち切った局があれば同じペアの2局を集計から除いた。

## 結果

候補の勝ちを1点、引き分けを0.5点、負けを0点とし、有効なペアごとに2局の平均得点を求めた。
同じ開始手順から指した2局の結果には相関があり得るため、ペアの平均得点を観測単位として得点率と95%信頼区間を求め、得点率と区間の両端をそれぞれ[棋力差に換算した](../../guides/sprt.md#統計的手続き)。
棋力差の単位はEloで、正の値は候補が強いことを示す。
表のペンタノミアル度数は、候補の2局の合計が0点、0.5点、1点、1.5点、2点だったペアの数をこの順に並べたものである。

| 項目 | 結果 |
|---|---|
| ペア数 | 有効200（400局）、破棄0 |
| 候補の成績 | 188勝191敗21分、得点率49.63% |
| ペンタノミアル度数 | `[42, 9, 99, 10, 40]` |
| 棋力差と95%信頼区間 | −2.6 Elo（−34.4〜+29.2 Elo） |
| [エンジン異常](../../guides/sprt.md#異常時の裁定) | 不正着手、クラッシュ、応答タイムアウト、時間切れ、拒否着手はいずれも0件 |
| 対局実行器の実経過時間（並行した時間は1回だけ計上） | 865.1秒 |

## 結論

Gを基準にすると、GM11の棋力差は−2.6 Eloと推定された。
95%信頼区間は0を含んだ。1手2万ノードの直接対局では、整数化によるずれを減らしても得点率の上昇を確認できなかった。
