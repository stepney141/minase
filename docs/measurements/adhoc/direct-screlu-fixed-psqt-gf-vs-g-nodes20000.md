# 第3世代に一定の補正を加えたときの棋力

## 目的

[旧系列で序中盤に使った補正](direct-screlu-correction-by-piece.md)を、盤上の駒の残り枚数にかかわらず一定の大きさで加えた場合の効果を調べた。

基準のGは、[第3世代の教師ファイル129本で学んだ評価関数](direct-screlu-generation-matches.md)である。
候補のGFは、Gの駒位置表に、旧系列で得た補正量の1/2を加えたものである。
この1/2は、元の補正量を評価値の単位に換算した値に掛ける係数である。
駒の種類と升ごとに、表に加える点数を最も近い整数に丸め、ちょうど中間なら偶数を選んだ。
記号の末尾のFは、駒数で補正量を変えないことを示す。[係数を選んだ根拠と重みの作成手順](direct-screlu-fixed-psqt.md)は6通りの比較をまとめた記録に示した。

旧系列は駒の残り枚数に応じて序中盤用と終盤用の駒位置表を補間し、第1層から直接出力を求める。
第3世代の構造では駒位置表は1つで、出力を求めるためにさらに3層を通す。

探索速度の影響を抑えるため、両者とも1手の探索を2万ノードまでとした。

## コマンドライン

`data/matches`と`data/strength-20261213`がある作業ツリーのルートで実行する。
以下のパスは測定機で使ったものである。別の場所に重みを置く場合は、「エンジン」節のSHA-256と一致するファイルのパスを`EvalFile`に指定する。

対局の実行と集計にはminase 3.4.0を使った。
この対局実行器のSHA-256は`84647d24cf215c67d4213d7be47c5191b48c8b568d056c7d1cdfd9696cc8effb`である。
両者のエンジンは、対局実行器が指定のコミットからオフラインで最大4並列でビルドする。
測定機固有のコマンド`compute`でメモリ使用量を制限し、`taskset`で使用するコアを指定した。
同時に進める対局数の上限は`--concurrency`で指定する。

新たに対局するときは、`test`で保存先が未使用であることを確かめる。
ペアごとの得点分布、棋力差、95%信頼区間と異常件数は`match run`の最終出力で確認する。
保存済みの対局を集計するときは、`dir=`の行から末尾までを実行する。
`jq`で`summary.json`の実経過時間を秒に換算し、`pairs`から破棄したペアを除いて候補の勝ち、負け、引き分けを数える。

```bash
set -euo pipefail
test ! -e data/matches/direct-screlu-fixed-psqt-gf-vs-g-nodes20000
compute env CARGO_BUILD_JOBS=4 CARGO_NET_OFFLINE=true taskset -c 15-18 data/strength-20261213/runner-3.4.0/minase match run \
  --run-dir data/matches/direct-screlu-fixed-psqt-gf-vs-g-nodes20000 --seed 6813004000000 \
  --candidate commit:e057548780ba86738fd1c25bcd67ab24b49b7430 \
  --candidate-option EvalFile="$PWD/data/strength-20261213/resume-20261214/fixed-psqt/build-initial/c7d043fb6acfbbf9ca1501010f649df6bc823926c2a200bcc37c3ce5602d8e63.bin" \
  --baseline commit:e057548780ba86738fd1c25bcd67ab24b49b7430 \
  --baseline-option EvalFile="$PWD/data/strength-20261213/resume-20261214/recipe-comparisons/415020879b9086772acb168397dfa406a1432350c151f87b635b3f271153d1a9.bin" \
  --rules lishogi \
  --each nodes=20000 \
  --concurrency 4 \
  elo --pairs 200
dir=data/matches/direct-screlu-fixed-psqt-gf-vs-g-nodes20000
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
書き換えたのは特徴量名と2つのハッシュで、学習で得た数値は変えていない。
両エンジンの実行ファイルのSHA-256は`7c96519496e3dcb0e87c269a28eed76d7557aac361a9f237085c9eae6373f24d`である。

| 役割 | 評価関数 | 重みのSHA-256 |
|---|---|---|
| 候補 | 一定の補正を加えた第3世代（GF） | `c7d043fb6acfbbf9ca1501010f649df6bc823926c2a200bcc37c3ce5602d8e63` |
| 基準 | 第3世代（G） | `415020879b9086772acb168397dfa406a1432350c151f87b635b3f271153d1a9` |

両エンジンと対局実行器で用いた[規則セット](../../rules/chu-shogi.md#第10章ローカルルール)は`lishogi`で、規則コードは`L1,L2,P0,P3,R1,E1,E3`である。
両エンジンとも1スレッドで、置換表（`USI_Hash`）には256 MiBを割り当てた。
相手の手番中の先読みと投了は無効にし、4,096手に達しない限り規則上の終局まで指した。
これらの設定は`--run-dir`で指定したディレクトリの`manifest.json`で確認した。

## 環境

2026年12月17日にIntel Core Ultra 7 265KF（物理・論理ともに20コア、メモリ30.9 GiB）で測定した。
対局には15〜18番のコアを使い、同時に最大4局を進めた。
ほかの測定と並行したため、「結果」節の経過時間は記録にとどめ、探索速度の比較には使わない。

開始手順の生成に使う乱数の種を`6813004000000`とし、初期局面から無作為に8〜12手進めた。
同じ開始手順で先後を入れ替えた2局を1ペアとした。
途中の成績にかかわらず200ペアすべてを指した。
ペアのうち1局でも4,096手に達して打ち切りになれば、両局とも集計から除いた。

## 結果

候補の勝ちを1点、引き分けを0.5点、負けを0点とし、有効なペアごとに2局の平均得点を求めた。
この平均得点を観測単位として得点率と95%信頼区間を求め、得点率と区間の両端をそれぞれ[棋力差に換算した](../../guides/sprt.md#統計的手続き)。
棋力差は候補から基準を引いた値であり、正の値は候補の勝ち越しを示す。
ペンタノミアル度数の行には、候補の2局の合計得点が0点、0.5点、1点、1.5点、2点だったペアの数をこの順に示す。

| 項目 | 結果 |
|---|---|
| ペア数 | 有効199（398局）、破棄1 |
| 候補の成績 | 228勝167敗3分、得点率57.66% |
| ペンタノミアル度数 | `[27, 3, 110, 0, 59]` |
| 棋力差と95%信頼区間 | +53.7 Elo（+22.3〜+86.0 Elo） |
| [エンジン異常](../../guides/sprt.md#異常時の裁定) | 不正着手、クラッシュ、応答タイムアウト、時間切れ、拒否着手はいずれも0件 |
| 対局実行器の実経過時間（並行した時間は1回だけ計上） | 1,566.8秒 |

破棄した1ペアでは1局を4,096手で打ち切り、もう1局は候補が勝った。
打ち切りの影響を調べるため、除外したペアも含めて計算し直した。
打ち切った1局を候補の負けとしたときの全400局の得点率は57.63%、勝ちとしたときは57.88%だった。

## 結論

基準のGに対する候補のGFの棋力差は+53.7 Eloと推定された。
95%信頼区間の下限も0を上回った。
打ち切った局の扱いを変えてもGFの勝ち越しは変わらなかった。
