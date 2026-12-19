# 第3世代と公開版v2.6.0の重みの対局（G 対 V）

## 目的

第3世代と旧系列の得点率の差が、旧系列の学習後に駒位置表を補正するとどれだけ変わるかを調べた。2種類の相手に、それぞれ第3世代と旧系列の補正前後の3種類を当てた。
今回は、候補に第3世代の評価関数（G）、基準に公開版v2.6.0の評価関数（V）を使って1手2万ノードで対局させた。
探索と時間配分の係数は両者とも第3世代用の値にそろえた。

## コマンドライン

対局記録と重みを保存したリポジトリのルートから実行する。
[係数の切り替えに使った実行ファイル](direct-screlu-depth-by-search-parameters.md#コマンドライン)を用意する。ビルドした `$out/release/minase` を、次のコマンドで候補として指定する `tuner` のパスに配置する。
両エンジンを起動して記録を取る対局実行器はminase 3.4.0で、実行ファイルのSHA-256は`84647d24cf215c67d4213d7be47c5191b48c8b568d056c7d1cdfd9696cc8effb`である。
`compute`は測定機でメモリ使用量を制限するコマンドである。
基準のエンジンは指定したコミットからオフラインで最大4並列でビルドする。
ペンタノミアル度数、棋力差、95%信頼区間と異常件数は`match run`の最終出力で確認する。
`jq`で`summary.json`から対局実行器の経過時間（並列分は重複せず）を秒に換算し、`pairs`に保存した有効ペアの記録から候補の勝ち、負け、引き分けを数える。
`EvalFile`には、「エンジン」節の表に示したSHA-256と一致する重みを置いたパスを指定する。

```bash
set -euo pipefail
test ! -e data/matches/direct-screlu-opponents-gen3-vs-v260-nodes20000
compute env CARGO_BUILD_JOBS=4 CARGO_NET_OFFLINE=true taskset -c 12-18 data/strength-20261213/runner-3.4.0/minase match run \
  --run-dir data/matches/direct-screlu-opponents-gen3-vs-v260-nodes20000 --seed 6813220000000 \
  --candidate "$PWD/data/strength-20261213/resume-20261214/parameter-play/tuner --protocol usi" \
  --candidate-option EvalFile="$PWD/data/strength-20261213/resume-20261214/recipe-comparisons/415020879b9086772acb168397dfa406a1432350c151f87b635b3f271153d1a9.bin" \
  --baseline commit:e057548780ba86738fd1c25bcd67ab24b49b7430 \
  --baseline-option EvalFile="$PWD/data/strength-20261213/resume-20261214/recipe-comparisons/2a5925b289d966f57d7e85e2cc779d8c2d03fbc702eaaff33c7ece538442b27b.bin" \
  --rules lishogi \
  --each nodes=20000 \
  --concurrency 7 \
  elo --pairs 200
dir=data/matches/direct-screlu-opponents-gen3-vs-v260-nodes20000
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

基準にはコミット`e057548780ba86738fd1c25bcd67ab24b49b7430`を使い、候補は同じ版で係数を指定できる`tuning`機能を有効にした。候補でも初期値を使い、係数の変更は指定しなかった。
実行ファイルのSHA-256は、候補が`6ab70613af14b19616b0e7e33afb71d9fc096f1b0a2898dc9e7bcf16cdd2c7e7`、基準が`7c96519496e3dcb0e87c269a28eed76d7557aac361a9f237085c9eae6373f24d`だった。

| 役割 | 評価関数 | 重みのSHA-256 |
|---|---|---|
| 候補 | 第3世代の教師129本で学んだ評価関数（G） | `415020879b9086772acb168397dfa406a1432350c151f87b635b3f271153d1a9` |
| 基準 | 公開版v2.6.0の評価関数（V） | `2a5925b289d966f57d7e85e2cc779d8c2d03fbc702eaaff33c7ece538442b27b` |

両者と対局実行器の[規則セット](../../rules/chu-shogi.md#第10章ローカルルール)は`lishogi`で、規則コードは`L1,L2,P0,P3,R1,E1,E3`である。
両者とも1スレッドで、置換表（`USI_Hash`）は256 MiBとした。
投了と相手の手番中の先読みは無効にした。

## 環境

2026年12月17日にIntel Core Ultra 7 265KF（物理・論理ともに20コア、メモリ30.9 GiB）で測定した。
対局には12〜18番のコアを使い、同時に最大7局を進めた。
ほかの測定と並行したため、結果に示す経過時間は記録にとどめ、探索速度の比較には使わない。

対局実行器が出力した乱数の種は `seed: 6813220000000` だった。同じ開始手順で先後を入れ替えて指す2局を1ペアとした。
途中の成績にかかわらず、あらかじめ決めた200ペアを指した。
少なくとも1局を4,096手で打ち切った場合はペアを破棄し、両局とも集計から除いた。

## 結果

候補の勝ちを1点、引き分けを0.5点、負けを0点とし、有効なペアごとに2局の平均得点を求めた。
[この平均得点を観測単位として、得点率とその95%信頼区間を棋力差に換算した](../../guides/sprt-reference.md#固定局数eloの推定)。
ペンタノミアル度数は、候補の合計得点が0点、0.5点、1点、1.5点、2点だったペアの数をこの順に示す。

| 項目 | 結果 |
|---|---|
| ペア数 | 有効200、破棄0 |
| 候補の成績 | 182勝216敗2分、得点率45.75% |
| ペンタノミアル度数 | `[43, 1, 129, 1, 26]` |
| 棋力差と95%信頼区間 | −29.6 Elo（−58.2〜−1.4 Elo） |
| [エンジン異常](../../guides/sprt.md#異常時の裁定) | 不正着手0件、クラッシュ0件、応答タイムアウト0件、時間切れ0件、拒否着手0件 |
| 対局実行器の累計経過時間 | 775.5秒 |

開始手順を含めて数えると、第10ペア第1局で基準が指した392手目の`3h3i`は、2万ノードより先に探索の深さの上限である256手に達した。
この局も規定どおり終局し、集計に含めた。

開始手順を含めて数えると、第109ペア第1局で候補が指した259手目の`9i9h`、263手目の`6i6h`、265手目の`11h11g`では、深さ1の探索を終える前に2万ノードに達した。
これらの手には深さ1まで読んだ評価値の記録がないが、候補は合法手を返した。この局も最後まで指し、勝敗の集計に含めた。

## 結論

基準のVに対するGの棋力差は−29.6 Eloと推定された。
95%信頼区間の上限も0を下回った。
