# 第1世代の教師から学んだ4周・種2と2周・種1をv2.6.0の探索係数で比べる

## 目的

学習期間と乱数の種の両方を変えて、4周と2周で学んだ重みを比べた。
[種を1にそろえた対局](nnue-archive-gen1-four-vs-two-epochs-seed1-nodes20000.md)と[2にそろえた対局](nnue-archive-gen1-four-vs-two-epochs-seed2-nodes20000.md)でも同じ開始手順を使った。
学習期間と種の影響を切り分けるには、これらの結果も必要になる。

両者とも[同じ学習器](../nnue-decay-to-end/nnue-decay-to-end-gen1-training.md)で第1世代の教師データ43本から学んだ。
訓練用の94,685,720局面をほぼ一通り学ぶ5,780回の更新を1周と数えた。
種を2として4周学んだ重みY2を候補に、種を1として2周学んだ重みE2を基準にした。
どちらも学習を終えるまでに学習率を初期値の約2.7%に下げた。
2周では11,560回、4周では23,120回重みを更新した。
学習率の下げ方は初めから異なるため、2周を終えた時点の重みからさらに2周学んだ場合の効果は分からない。

両者の[探索係数83項目](../../plans/archived/direct-screlu-search-coefficients.md)をv2.6.0の値にそろえた。
探索係数を替えると比較結果がどう変わるかを調べるため、[第3世代用の探索係数で指した対局](nnue-archive-gen1-four-seed2-vs-two-seed1-nodes20000.md)と同じ重みと開始手順を使った。

探索速度の影響を抑えるため、両者とも1手の探索を2万ノードまでとした。

## コマンドライン

`data/matches`と`data/strength-20261213`がある作業ツリーのルートで実行する。
実行ファイルと重みのパスは測定機での配置に合わせてある。
`EvalFile`には「エンジン」節に記したSHA-256と一致する重みファイルのパスを指定する。

対局の実行と集計にはminase 3.4.0を使った。
この対局実行器のSHA-256は`84647d24cf215c67d4213d7be47c5191b48c8b568d056c7d1cdfd9696cc8effb`である。
両者のエンジンは、対局実行器が指定のコミットからオフラインかつ最大4並列でビルドする。
測定機では独自のコマンド`compute`でメモリ使用量を制限し、`taskset`で使用するコアを指定した。
同時に進める対局数の上限は`--concurrency`で指定する。

新たに対局するときは、`test`で保存先が未使用であることを確かめる。
ペアごとの得点分布、棋力差、95%信頼区間、異常件数は`match run`の最終出力で確認する。
保存済みの対局を集計する場合は、`dir=`から始まる末尾の集計部分だけを実行する。
`jq`で`summary.json`の実経過時間を秒に換算し、`pairs`内の記録から候補の勝ち、負け、引き分けを数える。
破棄したペアを除くため、`category`に値のあるペアだけを選ぶ。

```bash
set -euo pipefail
test ! -e data/matches/nnue-archive-gen1-four-seed2-vs-two-seed1-legacy-search-nodes20000
compute env CARGO_BUILD_JOBS=4 CARGO_NET_OFFLINE=true taskset -c 0-16 data/strength-20261213/runner-3.4.0/minase match run \
  --run-dir data/matches/nnue-archive-gen1-four-seed2-vs-two-seed1-legacy-search-nodes20000 --seed 6813004000000 \
  --candidate commit:9275575114332847564f57fbd2fe643dfe6b61b5 \
  --candidate-option EvalFile="$PWD/data/strength-20261213/resume-20261214/recipe-comparisons/4aaa7bd470f8f0f6b2b4ea4d279b1995a996cce5cf50cc27ce5ab140dae31927.bin" \
  --baseline commit:9275575114332847564f57fbd2fe643dfe6b61b5 \
  --baseline-option EvalFile="$PWD/data/strength-20261213/resume-20261214/recipe-comparisons/6af02bf59ba629a48243e0cde75118cc243517ce4f998ebf7b9a89e48b201aa7.bin" \
  --rules lishogi \
  --each nodes=20000 \
  --concurrency 10 \
  elo --pairs 200
dir=data/matches/nnue-archive-gen1-four-seed2-vs-two-seed1-legacy-search-nodes20000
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

両者ともコミット`9275575114332847564f57fbd2fe643dfe6b61b5`を使い、評価関数の重みだけを替えた。
両エンジンの実行ファイルのSHA-256は`ec9183f1bffe0bfc872e97caa071c3b171fd58c3be8916cdc26ea649f56e9c5d`である。

Y2とE2には、[世代間の比較](direct-screlu-generation-matches.md#エンジン)と同じく、この版で読み込めるように入力特徴量の名前を`P`から`A`に変更した重みを使った。
書き換えたのはファイル先頭の特徴量名と検証用のハッシュ2つで、学習で得た数値は変えていない。

| 役割 | 評価関数 | 重みのSHA-256 |
|---|---|---|
| 候補 | 4周・種2（Y2） | `4aaa7bd470f8f0f6b2b4ea4d279b1995a996cce5cf50cc27ce5ab140dae31927` |
| 基準 | 2周・種1（E2） | `6af02bf59ba629a48243e0cde75118cc243517ce4f998ebf7b9a89e48b201aa7` |

両エンジンと対局実行器で用いた[規則セット](../../rules/chu-shogi.md#第10章ローカルルール)は`lishogi`で、規則コードは`L1,L2,P0,P3,R1,E1,E3`である。
両エンジンとも1スレッドで、置換表（`USI_Hash`）には256 MiBを割り当てた。
相手の手番中の先読み（Ponder）と投了は無効にした。
これらの設定は対局の保存先にある`manifest.json`で確認した。

## 環境

2026年12月19日にIntel Core Ultra 7 265KF（物理・論理ともに20コア、メモリ30.9 GiB）で測定した。
対局には0〜16番のコアを使い、同時に最大10局を進めた。
ほかの測定と並行したため、「結果」節の経過時間は記録にとどめ、探索速度の比較には使わない。

開始手順の生成に使う乱数の種を`6813004000000`とし、初期局面から無作為に8〜12手進めた。
同じ開始手順で先後を入れ替えた2局を1ペアとした。
対局数をあらかじめ200ペアと決め、途中の成績にかかわらず最後まで指した。
規則上の終局まで指し、4,096手に達した局は打ち切った。
先後の局数をそろえるため、どちらか1局でも打ち切ったペアは両局とも集計から除いた。

## 結果

候補の勝ちを1点、引き分けを0.5点、負けを0点とし、有効なペアごとに2局の平均得点を求めた。
この平均得点を観測単位として得点率と95%信頼区間を求め、得点率と区間の両端をそれぞれ[棋力差に換算した](../../guides/sprt.md#統計的手続き)。
換算した棋力差が正のとき、候補のほうが強いことを示す。
表のペンタノミアル度数は、候補の2局の合計得点が0点、0.5点、1点、1.5点、2点だったペアの数をこの順に示す。

| 項目 | 結果 |
|---|---|
| ペア数 | 有効200（400局）、破棄0 |
| 候補の成績 | 189勝171敗40分、得点率52.25% |
| ペンタノミアル度数 | `[33, 15, 91, 23, 38]` |
| 棋力差と95%信頼区間 | +15.6 Elo（−14.8〜+46.4 Elo） |
| [エンジン異常](../../guides/sprt.md#異常時の裁定) | 不正着手、クラッシュ、応答タイムアウト、時間切れ、拒否着手はいずれも0件 |
| 対局実行器の実経過時間（同時に指した時間は1回だけ数える） | 466.2秒 |

## 結論

基準のE2に対する候補のY2の棋力差は+15.6 Eloと推定された。
95%信頼区間が0を含むため、1手2万ノードでの優劣は判断できなかった。
第3世代用の探索係数を使った場合の推定値は+7.0 Eloで、このときの95%信頼区間も0を含んだ。
