# 旧型の補正版で探索係数21項目を旧版の値に戻した対局（C21 対 J）

## 目的

探索係数の調整で使う対局を半分に絞ったとき、調整結果がどれだけ変わるかを手がかりに、係数を2群に分けて対局成績を調べた。
候補C21には[旧型の補正版](direct-screlu-correction-by-piece.md)の重みを使い、第3世代用の探索係数のうち21項目を旧版v2.6.0の値に戻した。

第3世代の重みで[同時摂動確率近似法（SPSA）による調整](nnue-gen3-search-retune.md)を行ったときは、1回の更新で8通りの開始手順から先後を入れ替えて2局ずつ指した。
[更新の再計算](direct-screlu-spsa-halves.md)では、8ペアから4ペアを選び、得点差を2倍した。4ペアの選び方は70通りで、それぞれ3,750回の更新を通じて同じ順番の4ペアを使った。
調整で整数値が変わった探索係数83項目のうち、21項目はどの選び方でも開始値から元の調整と同じ方向に動いた。
残る62項目は、少なくとも1通りで最終値が開始値と一致するか、元の調整とは逆向きに動いた。
この対局でv2.6.0の値に戻したのは前者である。ほかの探索係数と時間配分の係数は第3世代用のままとした。

基準のJは、旧型と同じ教師ファイル30本を第3世代の構造と[標準レシピv4](../nnue-loss-and-layerstack-revision/nnue-loss-and-layerstack-revision-phase0-jcsa30.md)で学んだ重みと、第3世代用の探索係数を組み合わせた。
探索速度の影響を抑えるため、両者とも1手に読む局面数の上限を2万ノードにそろえた。

## コマンドライン

対局記録と重みを置いた主作業ツリーのルートから実行する。
[係数を指定できる実行ファイルのビルド手順](direct-screlu-depth-by-search-parameters.md#コマンドライン)に従い、生成した `$out/release/minase` を `tuner` という名前で `data/strength-20261213/resume-20261214/parameter-play/` に置く。
これを候補として使い、旧版の値に戻す21項目を `--candidate-option Tune_…` で指定する。

対局実行器はminase 3.4.0で、実行ファイルのSHA-256は`84647d24cf215c67d4213d7be47c5191b48c8b568d056c7d1cdfd9696cc8effb`である。
`compute`は測定機でメモリ使用量を制限するコマンドである。
対局実行器が `--baseline` で指定したコミットから、基準のエンジンをオフラインでビルドする。ビルドは最大4並列とする。

結果の節に示すペンタノミアル度数、棋力差、95%信頼区間と異常件数は`match run`の最終出力で確認する。
`jq`で`summary.json`から対局実行器の経過時間を秒に換算し、`pairs`に保存した有効ペアの記録から候補の勝ち、負け、引き分けを数える。
コマンド中の2つの `EvalFile` には、エンジンの節に示した重みを指定している。

```bash
set -euo pipefail
test ! -e data/matches/direct-screlu-spsa-corrected-21-vs-30-v4-nodes20000
compute env CARGO_BUILD_JOBS=4 CARGO_NET_OFFLINE=true taskset -c 12-18 data/strength-20261213/runner-3.4.0/minase match run \
  --run-dir data/matches/direct-screlu-spsa-corrected-21-vs-30-v4-nodes20000 --seed 6813220000000 \
  --candidate "$PWD/data/strength-20261213/resume-20261214/parameter-play/tuner --protocol usi" \
  --candidate-option EvalFile="$PWD/data/strength-20261213/resume-20261214/recipe-comparisons/d7a1edb63e8acab062eb24cc52fb137a610ffc8a94243c7a75f42c89e13f5451.bin" \
  --candidate-option Tune_LmrTtPvBase=5 \
  --candidate-option Tune_LmrTtPvValue=97 \
  --candidate-option Tune_LmrTtCapture=1 \
  --candidate-option Tune_LmrCutoffCount=51 \
  --candidate-option Tune_LmrTtMove=474 \
  --candidate-option Tune_LmrAlphaEval=1 \
  --candidate-option Tune_LmpSlope=20 \
  --candidate-option Tune_ReverseFutilityMultBase=181 \
  --candidate-option Tune_ReverseFutilityMultSlope=8 \
  --candidate-option Tune_CaptureFutilityBase=356 \
  --candidate-option Tune_NullMoveSlope=556 \
  --candidate-option Tune_NullMoveEvalDepth=45 \
  --candidate-option Tune_NullMoveFailHighBonus=62 \
  --candidate-option Tune_HistoryBonusCap=2009 \
  --candidate-option Tune_HistoryTtCutoffBonus=144 \
  --candidate-option Tune_CaptureHistoryScale=1404 \
  --candidate-option Tune_CorrectionMinorWeight=160 \
  --candidate-option Tune_CorrectionNonPawnWeight=99 \
  --candidate-option Tune_CorrectionContinuationWeight=200 \
  --candidate-option Tune_CorrectionContinuation6Weight=189 \
  --candidate-option Tune_QsearchSeeMargin=83 \
  --baseline commit:e057548780ba86738fd1c25bcd67ab24b49b7430 \
  --baseline-option EvalFile="$PWD/data/strength-20261213/resume-20261214/recipe-comparisons/3d456c9a5cf227c9d3fcb26472e96f2994c0656fa3e7e3f6c1f588ad6514e679.bin" \
  --rules lishogi \
  --each nodes=20000 \
  --concurrency 7 \
  elo --pairs 200
dir=data/matches/direct-screlu-spsa-corrected-21-vs-30-v4-nodes20000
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

基準にはコミット`e057548780ba86738fd1c25bcd67ab24b49b7430`を使い、候補も同じコミットからビルドした。候補では係数を指定できるように`tuning`機能を有効にした。
実行ファイルのSHA-256は、候補が`6ab70613af14b19616b0e7e33afb71d9fc096f1b0a2898dc9e7bcf16cdd2c7e7`、基準が`7c96519496e3dcb0e87c269a28eed76d7557aac361a9f237085c9eae6373f24d`だった。

| 役割 | 評価関数と対局者の記号 | 重みのSHA-256 |
|---|---|---|
| 候補 | 旧型の評価関数で序中盤の駒位置の点数を調整した補正版（C21） | `d7a1edb63e8acab062eb24cc52fb137a610ffc8a94243c7a75f42c89e13f5451` |
| 基準 | 旧型と同じ教師ファイル30本を使い、第3世代と同じ構造と標準レシピv4で学んだ重み（J） | `3d456c9a5cf227c9d3fcb26472e96f2994c0656fa3e7e3f6c1f588ad6514e679` |

両者と対局実行器の[規則セット](../../rules/chu-shogi.md#第10章ローカルルール)は`lishogi`で、規則コードは`L1,L2,P0,P3,R1,E1,E3`である。
両者とも1スレッドで、置換表（`USI_Hash`）は256 MiBとした。
投了と相手の手番中の先読みは無効にした。

## 環境

2026年12月17日にIntel Core Ultra 7 265KF（物理・論理ともに20コア、メモリ30.9 GiB）で測定した。
対局には12〜18番のコアを使い、同時に最大7局を進めた。
経過時間は、対局実行器が対局を開始してから終了するまでにかかった時間である。ほかの測定も並行していたので、探索速度の比較には使わない。

開始手順の生成に使う乱数の種を`6813220000000`とし、同じ手順で初期局面から進めた後、先後を入れ替えて指す2局を1ペアとした。
途中の成績にかかわらず、あらかじめ決めた200ペアを指した。
1局でも4,096手で勝敗が決まらなければ、そのペアの2局とも勝敗の集計から除いた。

## 結果

候補の勝ちを1点、引き分けを0.5点、負けを0点とし、有効なペアごとに2局の平均得点を求めた。
この平均得点を観測単位とし、[統計的手続き](../../guides/sprt.md#統計的手続き)に従って得点率とその95%信頼区間を棋力差に換算した。
異常件数には対局実行器の全項目を示した。拒否着手とは、審判が合法と判定した相手の着手をエンジンが受け付けなかった反則である。
ペンタノミアル度数は、候補の合計得点が0点、0.5点、1点、1.5点、2点だったペアの数をこの順に示す。

| 項目 | 結果 |
|---|---|
| ペア数 | 有効199、破棄1 |
| 候補の成績 | 250勝148敗0分、得点率62.81% |
| ペンタノミアル度数 | `[22, 0, 104, 0, 73]` |
| 棋力差と95%信頼区間 | +91.1 Elo（+58.6〜+125.2 Elo） |
| [エンジン異常](../../guides/sprt.md#異常時の裁定) | 不正着手0件、クラッシュ0件、応答タイムアウト0件、時間切れ0件、拒否着手0件 |
| 対局実行器の経過時間 | 784.6秒 |

破棄した1ペアでは1局を4,096手で打ち切り、もう1局は候補が勝った。
破棄したペアも含め、打ち切った1局を候補の負けとしたときの全400局の得点率は62.75%、勝ちとしたときは63.00%だった。

## 結論

基準のJに対するC21の棋力差は+91.1 Eloと推定された。
95%信頼区間の下限は0を上回り、この条件ではC21がJに勝ち越した。
打ち切った1局をC21の負けとしても勝ち越した。
