# 第3世代の教師で学習した重みを比べる（約4周かけて学習率を下げる効果、乱数の種2）

## 目的

同じ教師で約4周分の更新を行い、学習率を下げる期間が棋力にどう影響したかを調べた。
重みの名前では、FASTが短期、SLOWが長期の設定を示す。直後の数字は学習時の乱数の種、Bの後の数字は9,565回の更新を1区間としたときの区間番号である。
候補のFAST2B8は、乱数の種を2として短期の設定で76,520回更新した重みである。
基準のSLOW2B8は、乱数の種を2として長期の設定で76,520回更新した重みである。

[追加学習](direct-screlu-gen3-schedules.md)の教師データは、[第3世代の評価関数](../nnue-generation-iteration/nnue-generation-iteration-gen3-training.md)と同じ129ファイルである。
短期では標準レシピv4に合わせ、76,520回の更新で学習率を初期値の2.7%まで下げた。
長期では標準レシピv3に合わせ、390,656回の更新で初期値の2.7%まで下げる設定にし、76,520回で学習を終えた。
保存した重みは、[整数に変換して](direct-screlu-gen3-schedules.md#重みの照合値)対局に用いた。
両者の探索係数は第3世代向けに調整した値にそろえた。

探索速度の影響を抑えるため、両者とも1手の探索を2万ノードまでとした。

## コマンドライン

`data/matches`と`data/strength-20261213`がある主作業ツリーのルートで実行する。
以下に示すパスは測定機でのものである。
`EvalFile`には「エンジン」節に記したSHA-256と一致する重みファイルのパスを指定する。

両者のエンジンを起動して対局を進め、結果を集計する対局実行器にはminase 3.4.0を使った。
この対局実行器のSHA-256は`84647d24cf215c67d4213d7be47c5191b48c8b568d056c7d1cdfd9696cc8effb`である。
対局実行器は、指定のコミットから両者のエンジンをオフラインで最大4並列でビルドする。

測定機では`compute`コマンドでメモリ使用量を制限し、`taskset`で使用するコアを指定した。
同時に進める対局数の上限は`--concurrency`で指定する。

保存済みの対局を集計する場合は、次の手順のうち`dir=`の行から下だけを実行する。
`jq`で`summary.json`の実経過時間を秒に換算し、`pairs`から破棄したペアを除いて候補の勝ち、負け、引き分けを数える。

新たに対局するときは、先頭から実行する。
`test`で保存先が未使用であることを確かめ、`match run`の最終出力でペアごとの得点分布、棋力差とその95%信頼区間、異常件数を確認する。

```bash
set -euo pipefail
test ! -e data/matches/gen3-schedule-last-seed2-nodes20000
compute env CARGO_BUILD_JOBS=4 CARGO_NET_OFFLINE=true taskset -c 12-18 data/strength-20261213/runner-3.4.0/minase match run \
  --run-dir data/matches/gen3-schedule-last-seed2-nodes20000 --seed 6831000000000 \
  --candidate commit:e057548780ba86738fd1c25bcd67ab24b49b7430 \
  --candidate-option EvalFile="$PWD/data/strength-20261213/resume-20261214/recipe-comparisons/173df05ad2f8740acdef5be0924b2e007d170b6bf8643c82ff1a36b5c7f5c257.bin" \
  --baseline commit:e057548780ba86738fd1c25bcd67ab24b49b7430 \
  --baseline-option EvalFile="$PWD/data/strength-20261213/resume-20261214/recipe-comparisons/3269ccac709370a4f4cc2d8b6aa33446e4deacb14cb9bf8d787e325986082d96.bin" \
  --rules lishogi \
  --each nodes=20000 \
  --concurrency 7 \
  elo --pairs 200
dir=data/matches/gen3-schedule-last-seed2-nodes20000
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
| 候補 | 短期・種2・8回目（FAST2B8） | `173df05ad2f8740acdef5be0924b2e007d170b6bf8643c82ff1a36b5c7f5c257` |
| 基準 | 長期・種2・8回目（SLOW2B8） | `3269ccac709370a4f4cc2d8b6aa33446e4deacb14cb9bf8d787e325986082d96` |

両エンジンと対局実行器で用いた[規則セット](../../rules/chu-shogi.md#第10章ローカルルール)は`lishogi`で、規則コードは`L1,L2,P0,P3,R1,E1,E3`である。
両エンジンとも1スレッドで、置換表（`USI_Hash`）には256 MiBを割り当てた。
投了と相手の手番中の先読みは無効にし、4,096手に達しない限り規則上の終局まで指した。
これらの設定は対局の保存先にある`manifest.json`で確認した。

## 環境

2026年12月18日にIntel Core Ultra 7 265KF（物理・論理ともに20コア、メモリ30.9 GiB）で測定した。
対局には12〜18番のコアを使い、同時に最大7局を進めた。
ほかの測定と並行したため、開始時の空きメモリに応じて同時に進める対局数の上限を決めた。
「結果」節の経過時間は記録にとどめ、探索速度の比較には使わない。

開始手順の生成に使う乱数の種を`6831000000000`とし、初期局面から無作為に8〜12手進めた。
同じ開始手順で先後を入れ替えた2局を1ペアとした。
途中の成績にかかわらず200ペアすべてを指した。
ペアのうち1局でも4,096手に達して打ち切りになれば、両局とも集計から除いた。

## 結果

候補の勝ちを1点、引き分けを0.5点、負けを0点とし、有効なペアごとに2局の平均得点を求めた。
この平均得点を観測単位として得点率と95%信頼区間を求め、得点率と区間の両端をそれぞれ[棋力差に換算した](../../guides/sprt.md#統計的手続き)。
棋力差が正なら候補のほうが強い。

表のペンタノミアル度数には、平均得点の2倍に当たる2局の合計得点を使う。
候補の合計が0点、0.5点、1点、1.5点、2点だったペアの数をこの順に示す。

| 項目 | 結果 |
|---|---|
| ペア数 | 有効199（398局）、破棄1 |
| 候補の成績 | 239勝135敗24分、得点率63.07% |
| ペンタノミアル度数 | `[16, 8, 97, 12, 66]` |
| 棋力差と95%信頼区間 | +92.9 Elo（+62.1〜+125.3 Elo） |
| [エンジン異常](../../guides/sprt.md#異常時の裁定) | 不正着手、クラッシュ、応答タイムアウト、時間切れ、拒否着手はいずれも0件 |
| 対局実行器の実経過時間（並列の対局は重複して数えない） | 776.8秒 |

破棄した1ペアでは1局を4,096手で打ち切り、もう1局は候補が負けた。
破棄したペアも含め、打ち切った1局を候補の負けとしたときの全400局の得点率は62.75%、勝ちとしたときは63.00%だった。

## 結論

更新回数をそろえた場合、種2では約4周で学習率を下げ切るほうが強かった。
基準のSLOW2B8に対する候補のFAST2B8の棋力差は+92.9 Eloと推定された。
95%信頼区間の下限も0を上回った。
打ち切った局をすべて候補の負けとした場合にも、FAST2B8の勝ち越しは変わらなかった。
