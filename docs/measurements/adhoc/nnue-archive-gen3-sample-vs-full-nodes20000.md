# 平均二乗誤差を使って第3世代の教師43本と129本で学んだ重みを比べる

## 目的

第3世代の教師ファイル129本のうち、[3本に1本を選んだ43本](direct-screlu-approach-loss.md)で学んだ候補をQAと呼び、129本すべてで学んだ第3世代の重みを基準のGとして比べた。
QAは参照先の条件Aに当たる。
どちらも教師の評価値を733.12で割って勝率の対数オッズに換算し、予測した勝率と教師が示す勝率の平均二乗誤差を使って学んだ。

重みの更新回数はQAで25,496回、Gで76,520回だった。
学習時の乱数の種もQAでは2026120701、Gでは1と異なる。

探索速度の影響を抑えるため、両者とも1手の探索を2万ノードまでとした。

## コマンドライン

`data/matches`と`data/strength-20261213`があるリポジトリのルートで実行する。
以下では測定機での保存先を示す。別の場所に重みを置いた場合は、`EvalFile`に「エンジン」節に記したSHA-256と一致する重みファイルのパスを指定する。

対局実行器にはminase 3.4.0の`match run`を使った。
この実行ファイルのSHA-256は`84647d24cf215c67d4213d7be47c5191b48c8b568d056c7d1cdfd9696cc8effb`である。
両者のエンジンは、対局実行器が指定のコミットからオフラインで最大4並列でビルドする。
測定機専用のコマンド`compute`でメモリ使用量を制限し、`taskset`で使用するコアを指定した。
同時に進める対局数の上限は`--concurrency`で指定する。

新たに対局するときは、既存の記録を上書きしないように`test`で保存先が未使用であることを確かめる。
ペアごとの得点分布、棋力差、95%信頼区間と異常件数は`match run`の最終出力で確認する。
保存済みの対局を集計するときは、冒頭の`set -euo pipefail`を実行してから`dir=`の行以降を実行する。
`jq`で`summary.json`の実経過時間を秒に換算し、`pairs`から`category`が`null`のペアを除いて候補の勝ち、負け、引き分けを数える。

```bash
set -euo pipefail
test ! -e data/matches/nnue-archive-gen3-sample-vs-full-nodes20000
compute env CARGO_BUILD_JOBS=4 CARGO_NET_OFFLINE=true taskset -c 13-18 data/strength-20261213/runner-3.4.0/minase match run \
  --run-dir data/matches/nnue-archive-gen3-sample-vs-full-nodes20000 --seed 6813004000000 \
  --candidate commit:e057548780ba86738fd1c25bcd67ab24b49b7430 \
  --candidate-option EvalFile="$PWD/data/strength-20261213/resume-20261214/recipe-comparisons/5677cac539a3bce192ae38e1c74ea7cfba4c8b089016d604979d66d693971056.bin" \
  --baseline commit:e057548780ba86738fd1c25bcd67ab24b49b7430 \
  --baseline-option EvalFile="$PWD/data/strength-20261213/resume-20261214/recipe-comparisons/415020879b9086772acb168397dfa406a1432350c151f87b635b3f271153d1a9.bin" \
  --rules lishogi \
  --each nodes=20000 \
  --concurrency 6 \
  elo --pairs 200
dir=data/matches/nnue-archive-gen3-sample-vs-full-nodes20000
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
| 候補 | 教師43本で学んだ重み（QA） | `5677cac539a3bce192ae38e1c74ea7cfba4c8b089016d604979d66d693971056` |
| 基準 | 教師129本で学んだ第3世代の重み（G） | `415020879b9086772acb168397dfa406a1432350c151f87b635b3f271153d1a9` |

両エンジンと対局実行器で用いた[規則セット](../../rules/chu-shogi.md#第10章ローカルルール)は`lishogi`で、規則コードは`L1,L2,P0,P3,R1,E1,E3`である。
両エンジンとも1スレッドで、置換表（`USI_Hash`）には256 MiBを割り当てた。
相手の手番中の先読みと投了は無効にし、4,096手に達しない限り規則上の終局まで指した。
設定は、対局実行器が`--run-dir`の指定先に記録した`manifest.json`で確認した。

## 環境

2026年12月16日にIntel Core Ultra 7 265KF（物理・論理ともに20コア、メモリ30.9 GiB）で測定した。
対局には13〜18番のコアを使い、同時に最大6局を進めた。
ほかの測定と並行したため、「結果」節の経過時間は記録にとどめ、探索速度の比較には使わない。

開始手順の生成に使う乱数の種を`6813004000000`とし、初期局面から無作為に8〜12手進めた。
先後の差と開始局面の影響を抑えるため、同じ開始手順で先後を入れ替えた2局を1ペアとした。
途中の成績にかかわらず200ペアすべてを指した。
ペアのうち1局でも4,096手に達して打ち切りになれば、両局とも集計から除いた。

## 結果

候補の勝ちを1点、引き分けを0.5点、負けを0点とし、有効なペアごとに2局の平均得点を求めた。
この平均得点を観測単位として得点率と95%信頼区間を求め、得点率と区間の両端をそれぞれ[棋力差に換算した](../../guides/sprt.md#統計的手続き)。
棋力差の単位はEloで、正の値は候補のほうが強いことを示す。
ペアごとの得点分布を示すペンタノミアル度数は、2局の合計得点を使って求めた。
表では候補の合計が0点、0.5点、1点、1.5点、2点だったペアの数をこの順に示す。

| 項目 | 結果 |
|---|---|
| ペア数 | 有効199（398局）、破棄1 |
| 候補の成績 | 152勝232敗14分、得点率39.95% |
| ペンタノミアル度数 | `[53, 11, 115, 3, 17]` |
| 棋力差と95%信頼区間 | −70.8 Elo（−100.2〜−42.4 Elo） |
| [エンジン異常](../../guides/sprt.md#異常時の裁定) | 不正着手、クラッシュ、応答タイムアウト、時間切れ、拒否着手はいずれも0件 |
| 対局実行器の経過時間（同時に進めた分を重複して数えない） | 903.0秒 |

破棄した1ペアでは1局を4,096手で打ち切り、もう1局は候補が負けた。
打ち切りが得点率に与えうる影響を確かめるため、破棄したペアも含めて集計し直した。
打ち切った1局を候補の負けとしたときの全400局の得点率は39.75%、勝ちとしたときは40.00%だった。

## 結論

基準のGに対する候補のQAの棋力差は−70.8 Eloと推定された。
95%信頼区間の上限も0を下回った。
教師を43本に絞った側では重みの更新回数が少なく、乱数の種も違うため、教師の本数だけの効果は求められない。
