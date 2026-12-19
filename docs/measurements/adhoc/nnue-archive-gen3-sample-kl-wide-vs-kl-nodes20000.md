# 第3世代の教師43本で換算尺度を替えたときの棋力（損失関数がカルバック・ライブラー情報量の場合）

## 目的

第3世代の教師ファイル129本から[3本に1本を選んだ43本](direct-screlu-approach-loss.md)で、換算尺度を替えたときに棋力がどれだけ変わるかを調べた。
損失関数は予測した勝率と教師が示す勝率のずれを測る。
教師の評価値をいくつで割って勝率の対数オッズに換算するかを換算尺度と呼ぶ。
参照先の条件A〜Dで学んだ重みをここでは順にQA、QB、QC、QDと呼ぶ。

どちらも損失関数にカルバック・ライブラー情報量を使い、換算尺度を基準のQCでは733.12、候補のQDでは1,039.58とした。
訓練と検証には両者で同じ局面を使った。学習時の乱数の種は2026120701にそろえ、いずれも重みを25,496回更新した。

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
test ! -e data/matches/nnue-archive-gen3-sample-kl-wide-vs-kl-nodes20000
compute env CARGO_BUILD_JOBS=4 CARGO_NET_OFFLINE=true taskset -c 14-18 data/strength-20261213/runner-3.4.0/minase match run \
  --run-dir data/matches/nnue-archive-gen3-sample-kl-wide-vs-kl-nodes20000 --seed 6813004000000 \
  --candidate commit:e057548780ba86738fd1c25bcd67ab24b49b7430 \
  --candidate-option EvalFile="$PWD/data/strength-20261213/resume-20261214/recipe-comparisons/d225fc33274b01396022c7995e9e02e4acf576e5bd447db6271987cf249d74c3.bin" \
  --baseline commit:e057548780ba86738fd1c25bcd67ab24b49b7430 \
  --baseline-option EvalFile="$PWD/data/strength-20261213/resume-20261214/recipe-comparisons/6080b68a56c05af83cca395af29f19586d99db3bbe658593cd30da4e74b99561.bin" \
  --rules lishogi \
  --each nodes=20000 \
  --concurrency 5 \
  elo --pairs 200
dir=data/matches/nnue-archive-gen3-sample-kl-wide-vs-kl-nodes20000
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
| 候補 | カルバック・ライブラー情報量・1,039.58（QD） | `d225fc33274b01396022c7995e9e02e4acf576e5bd447db6271987cf249d74c3` |
| 基準 | カルバック・ライブラー情報量・733.12（QC） | `6080b68a56c05af83cca395af29f19586d99db3bbe658593cd30da4e74b99561` |

両エンジンと対局実行器で用いた[規則セット](../../rules/chu-shogi.md#第10章ローカルルール)は`lishogi`で、規則コードは`L1,L2,P0,P3,R1,E1,E3`である。
両エンジンとも1スレッドで、置換表（`USI_Hash`）には256 MiBを割り当てた。
相手の手番中の先読みと投了は無効にし、4,096手に達しない限り規則上の終局まで指した。
設定は、対局実行器が`--run-dir`の指定先に記録した`manifest.json`で確認した。

## 環境

2026年12月16日にIntel Core Ultra 7 265KF（物理・論理ともに20コア、メモリ30.9 GiB）で測定した。
対局には14〜18番のコアを使い、同時に最大5局を進めた。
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
| ペア数 | 有効200（400局）、破棄0 |
| 候補の成績 | 194勝191敗15分、得点率50.38% |
| ペンタノミアル度数 | `[39, 8, 105, 7, 41]` |
| 棋力差と95%信頼区間 | +2.6 Elo（−28.6〜+33.9 Elo） |
| [エンジン異常](../../guides/sprt.md#異常時の裁定) | 不正着手、クラッシュ、応答タイムアウト、時間切れ、拒否着手はいずれも0件 |
| 対局実行器の経過時間（同時に進めた分を重複して数えない） | 1,027.9秒 |

## 結論

カルバック・ライブラー情報量を使って換算尺度を広げたとき、基準のQCに対する候補のQDの棋力差は+2.6 Eloと推定された。
95%信頼区間は0を含み、この条件で優劣を特定できなかった。
