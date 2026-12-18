# 標準レシピv3で検証損失が最小だった重みと学習を終えた重みをv2.6.0の探索係数で比べる

## 目的

同じ学習で、対局に使う重みを選ぶ時点によって棋力がどう変わるかを調べた。

両者とも[同じ学習器](../nnue-decay-to-end/nnue-decay-to-end-gen1-training.md)で第1世代の教師データ43本から学んだ。
訓練用の94,685,720局面をほぼ一通り学ぶ5,780回の更新を1周と数えた。
標準レシピv3で学習したときは、学習に使わなかった局面で測った誤差（検証損失）が2周目に最小になり、3周目で学習を打ち切った。
同じ学習経過のうち、2周目を終えた時点の重みXを候補、3周目を終えた時点の重みXLを基準とした。更新回数は順に11,560回、17,340回である。

両者の[探索係数83項目](../../plans/archived/direct-screlu-search-coefficients.md)をv2.6.0の値にそろえた。
探索係数を替えると比較結果がどう変わるかを調べるため、[第3世代用の探索係数で指した対局（`e0575487`）](nnue-archive-gen1-early-best-vs-early-last-nodes20000.md)と同じ重みと開始手順を使った。

探索速度の影響を抑えるため、両者とも1手の探索を2万ノードまでとした。

## コマンドライン

作業ツリーのルートで実行する。対局の保存先は`data/matches`、対局実行器と重みの置き場所は`data/strength-20261213`である。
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
test ! -e data/matches/nnue-archive-gen1-early-best-vs-early-last-legacy-search-nodes20000
compute env CARGO_BUILD_JOBS=4 CARGO_NET_OFFLINE=true taskset -c 0-16 data/strength-20261213/runner-3.4.0/minase match run \
  --run-dir data/matches/nnue-archive-gen1-early-best-vs-early-last-legacy-search-nodes20000 --seed 6813004000000 \
  --candidate commit:9275575114332847564f57fbd2fe643dfe6b61b5 \
  --candidate-option EvalFile="$PWD/data/strength-20261213/resume-20261214/recipe-comparisons/4833cf6812234c1d68af0ba6559e1798b220c9a1d20c905be6e1e81bcc036c3c.bin" \
  --baseline commit:9275575114332847564f57fbd2fe643dfe6b61b5 \
  --baseline-option EvalFile="$PWD/data/strength-20261213/resume-20261214/recipe-comparisons/85d089e1835e2f11841a781ab0c18add58691bf18075781091e1cafb18408d7e.bin" \
  --rules lishogi \
  --each nodes=20000 \
  --concurrency 10 \
  elo --pairs 200
dir=data/matches/nnue-archive-gen1-early-best-vs-early-last-legacy-search-nodes20000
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

両者とも探索係数83項目をv2.6.0にそろえたコミット`9275575114332847564f57fbd2fe643dfe6b61b5`を使い、評価関数の重みだけを替えた。
両エンジンの実行ファイルのSHA-256は`ec9183f1bffe0bfc872e97caa071c3b171fd58c3be8916cdc26ea649f56e9c5d`である。

Xには、[世代間の比較](direct-screlu-generation-matches.md#エンジン)と同じく、この版で読み込めるように入力特徴量の名前を`P`から`A`に変更した重みを使った。
書き換えたのはファイル先頭の特徴量名と検証用のハッシュ2つで、学習で得た数値は変えていない。
XLは早期終了時に保存した学習状態の入力特徴量名を同様に変更し、対局用に書き出した。
[検証損失が最小だった時点の学習状態から同じ手順で書き出した重み](nnue-archive-gen1-early-best-vs-early-last-nodes20000.md#エンジン)が、変換後のXとバイト単位で一致することも確認した。

| 役割 | 評価関数 | 重みのSHA-256 |
|---|---|---|
| 候補 | v3の2周目（X） | `4833cf6812234c1d68af0ba6559e1798b220c9a1d20c905be6e1e81bcc036c3c` |
| 基準 | v3の3周目（XL） | `85d089e1835e2f11841a781ab0c18add58691bf18075781091e1cafb18408d7e` |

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
| ペア数 | 有効198（396局）、破棄2 |
| 候補の成績 | 179勝184敗33分、得点率49.37% |
| ペンタノミアル度数 | `[40, 15, 90, 16, 37]` |
| 棋力差と95%信頼区間 | −4.4 Elo（−36.2〜+27.3 Elo） |
| [エンジン異常](../../guides/sprt.md#異常時の裁定) | 不正着手、クラッシュ、応答タイムアウト、時間切れ、拒否着手はいずれも0件 |
| 対局実行器の実経過時間（同時に指した時間は1回だけ数える） | 510.6秒 |

全400局で開始手順を除いた156,851手では、探索の停止理由はいずれも探索量の上限（2万ノード）だった。深さの上限の256手で止まった手はなかった。

第25ペアの第1局と第45ペアの第2局を4,096手で打ち切った。
両ペアで打ち切らなかった2局は、いずれも候補が負けた。
ペアの破棄が得点率に与えうる影響を全400局で調べた。
打ち切った2局をすべて候補の負けとしたときの全400局の得点率は48.88%、すべて勝ちとしたときは49.38%だった。

## 結論

基準のXLに対する候補のXの棋力差は−4.4 Eloと推定された。
95%信頼区間が0を含むため、1手2万ノードでの優劣は判断できなかった。
第3世代用の探索係数を使った場合の推定値は+8.7 Eloで、このときの95%信頼区間も0を含んだ。
