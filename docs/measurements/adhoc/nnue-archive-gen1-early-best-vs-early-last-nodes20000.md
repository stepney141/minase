# 検証損失が最小の時点と早期終了の時点の重みを比べる

## 目的

第1世代の教師データ43本を標準レシピv3で学び、検証損失が最小だった時点と早期終了した時点のどちらの重みが強いかを調べた。
[学習記録](../nnue-decay-to-end/nnue-decay-to-end-gen1-training.md)の「現行の条件」が標準レシピv3に当たる。

候補のXは、検証損失が最小になった2周目の11,560回目の更新時点の重みである。
基準のXLには、そこからさらに約1周に当たる5,780回の更新を経て早期終了した時点の重みを使った。
同じ学習で得た重みから、対局に使うものを選ぶ時点だけを変えた。

訓練用の94,685,720局面を1回の更新で使う16,384局面で割り、端数を切り捨てると5,779回になる。
学習器はその半分を切り上げた2,890回を単位とするため、ここでは5,780回の更新を約1周と数えた。

探索速度の影響を抑えるため、両者とも1手の探索を2万ノードまでとした。

## コマンドライン

`data/matches`と`data/strength-20261213`がある作業ツリーのルートで実行する。
以下に示すパスは測定機でのものである。
`EvalFile`には「エンジン」節に記したSHA-256と一致する重みファイルのパスを指定する。

対局の実行と集計にはminase 3.4.0を使った。
この対局実行器のSHA-256は`84647d24cf215c67d4213d7be47c5191b48c8b568d056c7d1cdfd9696cc8effb`である。
両者のエンジンは、対局実行器が指定のコミットからオフラインで最大4並列でビルドする。
測定機では`compute`でメモリ使用量を制限し、`taskset`で使用するコアを指定した。
同時に進める対局数の上限は`--concurrency`で指定する。

新たに対局するときは、`test`で保存先が未使用であることを確かめる。
ペアごとの得点分布、棋力差、95%信頼区間と異常件数は`match run`の最終出力で確認する。
保存済みの対局を集計するときは、`dir=`の行から実行する。
`jq`で`summary.json`の実経過時間を秒に換算し、`pairs`から破棄したペアを除いて候補の勝ち、負け、引き分けを数える。

```bash
set -euo pipefail
test ! -e data/matches/nnue-archive-gen1-early-best-vs-early-last-nodes20000
compute env CARGO_BUILD_JOBS=4 CARGO_NET_OFFLINE=true taskset -c 4-10 data/strength-20261213/runner-3.4.0/minase match run \
  --run-dir data/matches/nnue-archive-gen1-early-best-vs-early-last-nodes20000 --seed 6813004000000 \
  --candidate commit:e057548780ba86738fd1c25bcd67ab24b49b7430 \
  --candidate-option EvalFile="$PWD/data/strength-20261213/resume-20261214/recipe-comparisons/4833cf6812234c1d68af0ba6559e1798b220c9a1d20c905be6e1e81bcc036c3c.bin" \
  --baseline commit:e057548780ba86738fd1c25bcd67ab24b49b7430 \
  --baseline-option EvalFile="$PWD/data/strength-20261213/resume-20261214/recipe-comparisons/85d089e1835e2f11841a781ab0c18add58691bf18075781091e1cafb18408d7e.bin" \
  --rules lishogi \
  --each nodes=20000 \
  --concurrency 7 \
  elo --pairs 200
dir=data/matches/nnue-archive-gen1-early-best-vs-early-last-nodes20000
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
Xには、[世代間の比較](direct-screlu-generation-matches.md#エンジン)と同じく、この版で読み込めるように入力特徴量の名前を`P`から`A`に変更した重みを使った。
XLは早期終了時に保存した学習状態の入力特徴量名を同様に変更し、対局用に書き出した。
検証損失が最小のときも同じ手順で書き出し、変換済みのXとバイト単位で一致することを確認した。
両エンジンの実行ファイルのSHA-256は`7c96519496e3dcb0e87c269a28eed76d7557aac361a9f237085c9eae6373f24d`である。

| 役割 | 評価関数 | 重みのSHA-256 |
|---|---|---|
| 候補 | 標準レシピv3で検証損失が最小の時点（X） | `4833cf6812234c1d68af0ba6559e1798b220c9a1d20c905be6e1e81bcc036c3c` |
| 基準 | 標準レシピv3で早期終了した時点（XL） | `85d089e1835e2f11841a781ab0c18add58691bf18075781091e1cafb18408d7e` |

両エンジンと対局実行器で用いた[規則セット](../../rules/chu-shogi.md#第10章ローカルルール)は`lishogi`で、規則コードは`L1,L2,P0,P3,R1,E1,E3`である。
両エンジンとも1スレッドで、置換表（`USI_Hash`）には256 MiBを割り当てた。
相手の手番中の先読みと投了は無効にし、4,096手に達しない限り規則上の終局まで指した。
これらの設定は対局の保存先にある`manifest.json`で確認した。

## 環境

2026年12月16日にIntel Core Ultra 7 265KF（物理・論理ともに20コア、メモリ30.9 GiB）で測定した。
対局には4〜10番のコアを使い、同時に最大7局を進めた。
ほかの測定と並行したため、「結果」節の経過時間は記録にとどめ、探索速度の比較には使わない。

開始手順の生成に使う乱数の種を`6813004000000`とし、初期局面から無作為に8〜12手進めた。
同じ開始手順で先後を入れ替えた2局を1ペアとした。
途中の成績にかかわらず200ペアすべてを指した。
ペアのうち1局でも4,096手に達して打ち切りになれば、両局とも集計から除いた。

## 結果

候補の勝ちを1点、引き分けを0.5点、負けを0点とし、有効なペアごとに2局の平均得点を求めた。
この平均得点を観測単位として得点率と95%信頼区間を求め、得点率と区間の両端をそれぞれ[棋力差に換算した](../../guides/sprt.md#統計的手続き)。
棋力差が正なら候補のほうが強い。
得点分布を示すペンタノミアル度数には2局の合計得点を使う。
表では候補の合計が0点、0.5点、1点、1.5点、2点だったペアの数をこの順に示す。

| 項目 | 結果 |
|---|---|
| ペア数 | 有効199（398局）、破棄1 |
| 候補の成績 | 195勝185敗18分、得点率51.26% |
| ペンタノミアル度数 | `[37, 9, 102, 9, 42]` |
| 棋力差と95%信頼区間 | +8.7 Elo（−22.5〜+40.2 Elo） |
| [エンジン異常](../../guides/sprt.md#異常時の裁定) | 不正着手、クラッシュ、応答タイムアウト、時間切れ、拒否着手はいずれも0件 |
| 対局実行器の実経過時間（並行した時間は1回だけ計上） | 691.2秒 |

破棄した1ペアでは1局を4,096手で打ち切り、もう1局は候補が負けた。
破棄したペアも含め、打ち切った1局を候補の負けとしたときの全400局の得点率は51.00%、勝ちとしたときは51.25%だった。

## 結論

早期終了時のXLに対する検証損失が最小だった時点のXの棋力差は+8.7 Eloと推定された。
95%信頼区間は0を含み、この学習でどちらの時点を選ぶと強くなるかは特定できなかった。
