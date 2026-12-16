# 同点の手の順序に使う表だけを補正した旧型と第3世代との対局

## 目的

第1層から直接出力を求める旧型では、局面の採点に使う駒位置表を[探索で手を読む順序](direct-screlu-secondary-key.md)にも使う。
第3世代を相手に、同点の手の順序に使う表だけを補正したときの成績を調べた。

[旧型で学習後に行った補正](direct-screlu-correction-by-piece.md)は序中盤用の駒位置表を変更している。補正前をU、補正後をCとする。
敵駒を取らない手を静かな手と呼ぶ。候補のUCでは、局面を先読みせずに採点する静的評価にUを使い、探索中に静かな手の点数が同じになったときだけCの表で順序を決めた。
静的評価に使う表の違いは、評価値を使った探索履歴の更新や枝刈りにも影響し得る。

基準のGには[第3世代用の教師ファイル129本で学んだ重み](direct-screlu-generation-matches.md)を使った。
両者の1手の探索を2万ノードまでとし、[補正前のUとG](nnue-archive-unadjusted-vs-gen3-nodes20000.md)および[補正後のCとG](direct-screlu-corrected-vs-gen3-nodes20000.md)の対局と同じ開始手順を使った。

## コマンドライン

対局記録と重みがある主作業ツリーのルートから実行する。
[同点の手を比較する実装の検証](direct-screlu-secondary-key.md#コマンドライン)に従って、候補用の `order-c` を用意する。
下の `--candidate` の指定には測定機のパスを使っている。作り直した場合は `--protocol usi` を残し、実行ファイルの絶対パスを差し替える。

対局実行器はminase 3.4.0で、実行ファイルのSHA-256は`84647d24cf215c67d4213d7be47c5191b48c8b568d056c7d1cdfd9696cc8effb`である。
`compute`は測定機でメモリ使用量を制限するコマンドである。
対局実行器は基準のエンジンを指定したコミットからオフラインで最大4並列でビルドする。

ペンタノミアル度数、棋力差、95%信頼区間と異常件数は`match run`の最終出力で確認する。
`jq`で保存した対局を再集計する際は、`summary.json`から対局実行器の経過時間（並列分は重複せず）を秒に換算し、`pairs`に保存した有効ペアの記録から候補の勝ち、負け、引き分けを数える。
`EvalFile`には、下表のSHA-256と一致する重みを置いたパスを指定する。

```bash
set -euo pipefail
test ! -e data/matches/direct-screlu-eval-u-order-c-vs-gen3-nodes20000
compute env CARGO_BUILD_JOBS=4 CARGO_NET_OFFLINE=true taskset -c 14-18 data/strength-20261213/runner-3.4.0/minase match run \
  --run-dir data/matches/direct-screlu-eval-u-order-c-vs-gen3-nodes20000 --seed 6813004000000 \
  --candidate "$PWD/data/strength-20261213/resume-20261214/quiet-order/order-c --protocol usi" \
  --candidate-option EvalFile="$PWD/data/strength-20261213/resume-20261214/recipe-comparisons/d45c5cb256bf20f9aa9c5357154eed5296e88c820f2f96edd00423cfdb505264.bin" \
  --baseline commit:e057548780ba86738fd1c25bcd67ab24b49b7430 \
  --baseline-option EvalFile="$PWD/data/strength-20261213/resume-20261214/recipe-comparisons/415020879b9086772acb168397dfa406a1432350c151f87b635b3f271153d1a9.bin" \
  --rules lishogi \
  --each nodes=20000 \
  --concurrency 5 \
  elo --pairs 200
dir=data/matches/direct-screlu-eval-u-order-c-vs-gen3-nodes20000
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

基準にはコミット`e057548780ba86738fd1c25bcd67ab24b49b7430`を使い。
候補は同じコミットから作り、静かな手の点数が同じときに順序を決める表を静的評価の表と別にした。
この表は候補の実行ファイルに組み込んだため、下表の重みは静的評価の表を含む `EvalFile` を指す。
実行ファイルのSHA-256は、候補が`8ef4ef63c5f5f2e41d4441ee01b0342d23875313225fd19665faf8fe0a2ec9c2`、基準が`7c96519496e3dcb0e87c269a28eed76d7557aac361a9f237085c9eae6373f24d`だった。

| 役割 | 評価関数 | 重みのSHA-256 |
|---|---|---|
| 候補 | 同点の比較用の表を補正した旧型（UC） | `d45c5cb256bf20f9aa9c5357154eed5296e88c820f2f96edd00423cfdb505264` |
| 基準 | 第3世代用の教師ファイル129本で学んだ重み（G） | `415020879b9086772acb168397dfa406a1432350c151f87b635b3f271153d1a9` |

両者と対局実行器の[規則セット](../../rules/chu-shogi.md#第10章ローカルルール)は`lishogi`で、規則コードは`L1,L2,P0,P3,R1,E1,E3`である。
両者とも1スレッドで、置換表（`USI_Hash`）は256 MiBとした。
投了と相手の手番中の先読みは無効にした。

## 環境

2026年12月17日にIntel Core Ultra 7 265KF（物理・論理ともに20コア、メモリ30.9 GiB）で測定した。
対局には14〜18番のコアを使い、同時に最大5局を進めた。
ほかの測定と並行したため、結果の表に示した経過時間は記録にとどめ、探索速度の比較には使わない。

開始手順の生成に使う乱数の種を`6813004000000`とし、同じ手順で初期局面から進めた後、先後を入れ替えて指す2局を1ペアとした。
途中の成績にかかわらず、あらかじめ決めた200ペアを指した。
ペアの2局のうち少なくとも1局が4,096手で打ち切りになった場合は、両局とも集計から除いた。

## 結果

候補の勝ちを1点、引き分けを0.5点、負けを0点とし、有効なペアごとに2局の平均得点を求めた。
[この平均得点を観測単位として、得点率とその95%信頼区間を棋力差に換算した](../../guides/sprt.md#統計的手続き)。
ペンタノミアル度数は、候補の合計得点が0点、0.5点、1点、1.5点、2点だったペアの数をこの順に示す。

| 項目 | 結果 |
|---|---|
| ペア数 | 有効199、破棄1 |
| 候補の成績 | 225勝172敗1分、得点率56.66% |
| ペンタノミアル度数 | `[37, 1, 97, 0, 64]` |
| 棋力差と95%信頼区間 | +46.5 Elo（+12.4〜+81.6 Elo） |
| [エンジン異常](../../guides/sprt.md#異常時の裁定) | 不正着手0件、クラッシュ0件、応答タイムアウト0件、時間切れ0件、拒否着手0件 |
| 対局実行器の経過時間（並列分は重複せず） | 1,065.6秒 |

開始手順を含めて数えると、第46ペア第2局で基準が指した285手目の`1i1h`では、深さ1の探索を終える前に2万ノードに達した。
この手には、深さ1まで読み終えたときの評価値がない。
手数の上限に達しない限り対局を最後まで続け、勝敗の集計に含めた。

集計から除いたペアでは、1局が4,096手で打ち切りになり、もう1局は候補が負けた。
破棄したペアも含め、打ち切った1局を候補の負けとしたときの全400局の得点率は56.38%、勝ちとしたときは56.63%だった。

## 結論

同点の手の順序に使う表だけを補正したUCの棋力差は、基準のGに対して+46.5 Eloと推定された。
95%信頼区間の下限も0を上回った。
打ち切った局の扱いを変えてもUCの勝ち越しは変わらなかった。
