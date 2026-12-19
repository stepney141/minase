# 第3世代の出力の除数を11から9に替えたときの棋力

## 目的

[駒得と静的評価値の関係](direct-screlu-approach.md)を調べたところ、駒得差が絶対値で1,500未満の範囲では、駒得差1点当たりの評価値の変化が旧系列の補正版で第3世代の約1.17倍だった。
そこで、学習後の第3世代の評価値を約1.22倍にすると、元の第3世代より強くなるかを調べた。

[第3世代の評価関数](direct-screlu-generation-matches.md)は、最終層の整数出力を11で割り、0に向かって小数部分を切り捨て、−28,999〜+28,999の範囲に収める。
この除数だけを9にした重みをG9とした。
学習した係数は変わらず、探索に渡す評価値の大きさは、端数処理と上限の影響を除いて11/9倍になる。

候補をG9、基準を元の第3世代の重みGとした。
両者とも[探索係数の変更](../../adr/use-the-v260-search-coefficients-with-the-corrected-direct-network.md)前のコミット`e0575487`を使った。

探索速度の影響を抑えるため、両者とも1手の探索を2万ノードまでとした。

## コマンドライン

`data/matches`と`data/strength-20261213`があるリポジトリのルートで実行する。
別の環境で実行する場合は実行ファイルのパスを替え、`EvalFile`に「エンジン」節に記したSHA-256と一致する重みファイルのパスを指定する。

対局実行器にはminase 3.4.0の`match run`を使った。
この実行ファイルのSHA-256は`84647d24cf215c67d4213d7be47c5191b48c8b568d056c7d1cdfd9696cc8effb`である。
対局実行器は指定のコミットから両者のエンジンをオフラインでビルドする。ここではビルドを最大4並列で行った。
測定機専用のコマンド`compute`でメモリ使用量を制限し、`taskset`で使用するコアを指定した。
同時に進める対局数の上限は`--concurrency`で指定する。

新たに対局するときは、既存の記録を上書きしないように`test`で保存先が未使用であることを確かめる。
ペアごとの得点分布、棋力差、95%信頼区間と異常件数は`match run`の最終出力で確認する。
保存済みの対局を集計するときは、冒頭の`set -euo pipefail`を実行してから`dir=`の行以降を実行する。
`category`が`null`のペアは手数上限で打ち切った局を含むため、集計から除く。
`jq`で`summary.json`の実経過時間を秒に換算し、有効なペアでの候補の勝ち、負け、引き分けを数える。

```bash
set -euo pipefail
test ! -e data/matches/nnue-archive-gen3-divisor9-vs-gen3-nodes20000
compute env CARGO_BUILD_JOBS=4 CARGO_NET_OFFLINE=true taskset -c 14-18 data/strength-20261213/runner-3.4.0/minase match run \
  --run-dir data/matches/nnue-archive-gen3-divisor9-vs-gen3-nodes20000 --seed 6813004000000 \
  --candidate commit:e057548780ba86738fd1c25bcd67ab24b49b7430 \
  --candidate-option EvalFile="$PWD/data/strength-20261213/resume-20261214/recipe-comparisons/23aaaad4270822e36c45c90d73c18ce352e07d408062362ad618599e65f01f33.bin" \
  --baseline commit:e057548780ba86738fd1c25bcd67ab24b49b7430 \
  --baseline-option EvalFile="$PWD/data/strength-20261213/resume-20261214/recipe-comparisons/415020879b9086772acb168397dfa406a1432350c151f87b635b3f271153d1a9.bin" \
  --rules lishogi \
  --each nodes=20000 \
  --concurrency 5 \
  elo --pairs 200
dir=data/matches/nnue-archive-gen3-divisor9-vs-gen3-nodes20000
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

両者ともコミット`e057548780ba86738fd1c25bcd67ab24b49b7430`を使い、第3世代の出力を割る整数だけを替えた。
GとG9には、[世代間の比較](direct-screlu-generation-matches.md#エンジン)と同じく、この版で読み込めるように入力特徴量の名前を`P`から`A`に変更した重みを使った。
[ファイルの先頭部分で特徴量名と2つのハッシュを書き換えた](direct-screlu-generation-matches/ages.py)。
学習で得た数値は変えていない。
両エンジンの実行ファイルのSHA-256は`7c96519496e3dcb0e87c269a28eed76d7557aac361a9f237085c9eae6373f24d`である。

| 役割 | 評価関数 | 重みのSHA-256 |
|---|---|---|
| 候補 | 除数9（G9） | `23aaaad4270822e36c45c90d73c18ce352e07d408062362ad618599e65f01f33` |
| 基準 | 第3世代（G） | `415020879b9086772acb168397dfa406a1432350c151f87b635b3f271153d1a9` |

両エンジンと対局実行器で用いた[規則セット](../../rules/chu-shogi.md#第10章ローカルルール)は`lishogi`で、規則コードは`L1,L2,P0,P3,R1,E1,E3`である。
両エンジンとも1スレッドで、置換表（`USI_Hash`）には256 MiBを割り当てた。
相手の手番中の先読みと投了は無効にし、4,096手に達しない限り規則上の終局まで指した。
設定は`--run-dir`で指定したディレクトリの`manifest.json`で確認した。

## 環境

2026年12月16日にIntel Core Ultra 7 265KF（物理20コア、論理20コア、メモリ30.9 GiB）で測定した。
対局には14〜18番のコアを使い、同時に最大5局を進めた。
ほかの測定と並行したため、「結果」節の経過時間は記録にとどめ、探索速度の比較には使わない。

開始手順の生成に使う乱数の種を`6813004000000`とし、ペアごとに初期局面から無作為に8〜12手進めた。
先後の差と開始局面の影響を抑えるため、同じ開始手順で先後を入れ替えた2局を1ペアとした。
途中の成績にかかわらず200ペアすべてを指した。
先後の局数をそろえるため、1局でも4,096手で打ち切りになったペアは両局とも集計から除いた。

## 結果

候補の勝ちを1点、引き分けを0.5点、負けを0点とし、有効なペアごとに2局の平均得点を求めた。
この平均得点を観測単位として得点率と95%信頼区間を求め、得点率と区間の両端をそれぞれ[棋力差に換算した](../../guides/sprt.md#統計的手続き)。
棋力差の単位はEloで、正の値は候補のほうが強いことを示す。
ペアごとの得点分布を示すペンタノミアル度数は、2局の合計得点を使って求めた。
表では候補の合計が0点、0.5点、1点、1.5点、2点だったペアの数をこの順に示す。

| 項目 | 結果 |
|---|---|
| ペア数 | 有効199（398局）、破棄1 |
| 候補の成績 | 187勝187敗24分、得点率50.00% |
| ペンタノミアル度数 | `[38, 11, 102, 9, 39]` |
| 棋力差と95%信頼区間 | 0.0 Elo（−31.1〜+31.1 Elo） |
| [エンジン異常](../../guides/sprt.md#異常時の裁定) | 不正着手、クラッシュ、応答タイムアウト、時間切れ、拒否着手はいずれも0件 |
| 対局実行器の実経過時間 | 1,248.9秒 |

集計から除いたペアでは、1局が4,096手で打ち切りになり、もう1局は候補が勝った。
打ち切りの影響を調べるため、破棄したペアも含めて集計し直した。
打ち切った1局を候補の負けとしたときの全400局の得点率は50.00%、勝ちとしたときは50.25%だった。

## 結論

基準のGに対する候補のG9の棋力差は0.0 Eloと推定された。
95%信頼区間は0を含み、この条件で除数を9に替えると強くなるかどうかは判別できなかった。
