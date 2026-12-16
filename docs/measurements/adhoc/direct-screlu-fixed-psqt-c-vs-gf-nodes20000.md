# 旧系列の補正版と一定の補正を加えた第3世代の棋力比較

## 目的

旧系列の補正版Cと、駒の残り枚数にかかわらず一定の補正を加えたGFを対局させた。
以下の得点率と棋力差はCから見た値である。
CとGFは構造や学習方法も異なるため、この対局だけで補正の効果は切り分けられない。
[補正前の対局](direct-screlu-corrected-vs-gen3-nodes20000.md)と開始手順をそろえた。

候補のCは、[旧系列の序中盤用の駒位置表を補正した評価関数](direct-screlu-correction-by-piece.md)である。
Gは、[第3世代の教師ファイル129本で学んだ評価関数](direct-screlu-generation-matches.md)である。
基準のGFは、Gの駒位置表に、旧系列で得た補正量の1/2を加えたものである。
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
test ! -e data/matches/direct-screlu-fixed-psqt-c-vs-gf-nodes20000
compute env CARGO_BUILD_JOBS=4 CARGO_NET_OFFLINE=true taskset -c 14-18 data/strength-20261213/runner-3.4.0/minase match run \
  --run-dir data/matches/direct-screlu-fixed-psqt-c-vs-gf-nodes20000 --seed 6813004000000 \
  --candidate commit:e057548780ba86738fd1c25bcd67ab24b49b7430 \
  --candidate-option EvalFile="$PWD/data/strength-20261213/resume-20261214/recipe-comparisons/d7a1edb63e8acab062eb24cc52fb137a610ffc8a94243c7a75f42c89e13f5451.bin" \
  --baseline commit:e057548780ba86738fd1c25bcd67ab24b49b7430 \
  --baseline-option EvalFile="$PWD/data/strength-20261213/resume-20261214/fixed-psqt/build-initial/c7d043fb6acfbbf9ca1501010f649df6bc823926c2a200bcc37c3ce5602d8e63.bin" \
  --rules lishogi \
  --each nodes=20000 \
  --concurrency 5 \
  elo --pairs 200
dir=data/matches/direct-screlu-fixed-psqt-c-vs-gf-nodes20000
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
両エンジンの実行ファイルのSHA-256は`7c96519496e3dcb0e87c269a28eed76d7557aac361a9f237085c9eae6373f24d`である。

| 役割 | 評価関数 | 重みのSHA-256 |
|---|---|---|
| 候補 | 旧系列の序中盤用の表を補正した重み（C） | `d7a1edb63e8acab062eb24cc52fb137a610ffc8a94243c7a75f42c89e13f5451` |
| 基準 | 一定の補正を加えた第3世代（GF） | `c7d043fb6acfbbf9ca1501010f649df6bc823926c2a200bcc37c3ce5602d8e63` |

両エンジンと対局実行器で用いた[規則セット](../../rules/chu-shogi.md#第10章ローカルルール)は`lishogi`で、規則コードは`L1,L2,P0,P3,R1,E1,E3`である。
両エンジンとも1スレッドで、置換表（`USI_Hash`）には256 MiBを割り当てた。
相手の手番中の先読みと投了は無効にし、4,096手に達しない限り規則上の終局まで指した。
これらの設定は`--run-dir`で指定したディレクトリの`manifest.json`で確認した。

## 環境

2026年12月17日にIntel Core Ultra 7 265KF（物理・論理ともに20コア、メモリ30.9 GiB）で測定した。
対局には14〜18番のコアを使い、同時に最大5局を進めた。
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
| ペア数 | 有効200（400局）、破棄0 |
| 候補の成績 | 216勝184敗0分、得点率54.00% |
| ペンタノミアル度数 | `[35, 0, 114, 0, 51]` |
| 棋力差と95%信頼区間 | +27.9 Elo（−3.5〜+59.7 Elo） |
| [エンジン異常](../../guides/sprt.md#異常時の裁定) | 不正着手、クラッシュ、応答タイムアウト、時間切れ、拒否着手はいずれも0件 |
| 対局実行器の実経過時間（並行した時間は1回だけ計上） | 1,096.4秒 |

GFが指した次の3手では、深さ1の探索を終える前に2万ノードに達した。
開始手順を含めると、第85ペア第2局の327手目の`3h3g`と、第158ペア第2局の389手目の`3h3g`および391手目の`4g4f`である。
これらの手には、深さ1まで読み終えたときの評価値がない。
手数の上限に達しない限り対局を最後まで続け、勝敗の集計に含めた。

## 結論

基準のGFに対する候補のCの棋力差は+27.9 Eloと推定された。
95%信頼区間は0を含み、1手2万ノードの200ペアでは、どちらが強いかは判断できなかった。
