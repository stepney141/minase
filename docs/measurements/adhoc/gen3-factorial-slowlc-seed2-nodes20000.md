# 第3世代の教師データで学習した重みを比べる（学習率を緩やかに下げた場合の最終時点と補正版、乱数の種2）

## 目的

学習率を緩やかに下げながら教師データを約4周学習した時点の重みを、旧系列の補正版と対局させた。
[学習率の下げ方と重みの選び方の比較](direct-screlu-gen3-schedules.md)では、[第3世代の評価関数](../nnue-generation-iteration/nnue-generation-iteration-gen3-training.md)と同じ129ファイルを教師データに使った。
[標準レシピv3](../../adr/archive/select-the-nnue-checkpoint-on-held-out-games.md)に合わせて、390,656回の更新で学習率を初期値の2.7%まで下げるように設定した。
この設定を長期と呼ぶ。
1周は19,123回の更新に当たる。実際の学習は4周と28回、計76,520回の更新で終えた。

重みの名前にあるSLOWは長期を表す。直後の数字は学習時の乱数の種、Bの後の数字は9,565回の更新を1区間としたときの区間番号である。
候補のSLOW2B8は、乱数の種を2として長期の設定で76,520回更新した時点の重みである。
基準のCは、旧系列の評価関数で[学習後に序中盤の駒位置表を補正した重み](../../adr/archive/use-the-selected-direct-network-for-play-and-search-comparisons.md)である。

学習時に保存した重みを、対局エンジンが読み込めるよう[整数に変換した](direct-screlu-gen3-schedules.md#重みの照合値)。
評価関数の差を調べるため、探索の仕方を決める係数は両者とも第3世代向けに調整した値にそろえた。

探索速度の影響を抑えるため、両者とも1手の探索を2万ノードまでとした。

## コマンドライン

`data/matches`と`data/strength-20261213`がある主作業ツリーのルート（この記録を置く作業ツリーの外）で実行する。
下のコマンドのパスは測定機での配置に合わせてある。別の場所に保存した場合は実行ファイルと重みのパスを読み替える。
`EvalFile`には「エンジン」節に記したSHA-256と一致する重みファイルのパスを指定する。

対局実行器には、対局用エンジンとは別に用意したminase 3.4.0を使った。
両者のエンジンを起動し、対局を進めて結果を集計する。
この対局実行器のSHA-256は`84647d24cf215c67d4213d7be47c5191b48c8b568d056c7d1cdfd9696cc8effb`である。
対局実行器は、指定のコミットから両者のエンジンを最大4並列でオフラインビルドする。

測定機では`compute`コマンドでメモリ使用量を制限し、`taskset`で使用するコアを指定した。
同時に進める対局数の上限は`--concurrency`で指定する。

新たに対局するときは、先頭から実行する。
`test`で保存先が未使用であることを確かめ、`match run`の最終出力でペアごとの得点分布、棋力差とその95%信頼区間、異常件数を確認する。

保存済みの対局を集計する場合は、次の手順のうち`dir=`の行から下だけを実行する。
`jq`で`summary.json`の実経過時間を秒に換算し、`pairs`から破棄したペアを除いて候補の勝ち、負け、引き分けを数える。
対局記録全体を読む2つ目の`jq`は、測定機のメモリ制限の下で実行した。

```bash
set -euo pipefail
test ! -e data/matches/gen3-factorial-slowlc-seed2-nodes20000
compute env CARGO_BUILD_JOBS=4 CARGO_NET_OFFLINE=true taskset -c 12-18 data/strength-20261213/runner-3.4.0/minase match run \
  --run-dir data/matches/gen3-factorial-slowlc-seed2-nodes20000 --seed 6831000000000 \
  --candidate commit:e057548780ba86738fd1c25bcd67ab24b49b7430 \
  --candidate-option EvalFile="$PWD/data/strength-20261213/resume-20261214/recipe-comparisons/3269ccac709370a4f4cc2d8b6aa33446e4deacb14cb9bf8d787e325986082d96.bin" \
  --baseline commit:e057548780ba86738fd1c25bcd67ab24b49b7430 \
  --baseline-option EvalFile="$PWD/data/strength-20261213/resume-20261214/recipe-comparisons/d7a1edb63e8acab062eb24cc52fb137a610ffc8a94243c7a75f42c89e13f5451.bin" \
  --rules lishogi \
  --each nodes=20000 \
  --concurrency 7 \
  elo --pairs 200
dir=data/matches/gen3-factorial-slowlc-seed2-nodes20000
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
両者の実行ファイルは同一で、SHA-256は`7c96519496e3dcb0e87c269a28eed76d7557aac361a9f237085c9eae6373f24d`である。

| 役割 | 評価関数 | 重みのSHA-256 |
|---|---|---|
| 候補 | 長期・種2・区間8（SLOW2B8） | `3269ccac709370a4f4cc2d8b6aa33446e4deacb14cb9bf8d787e325986082d96` |
| 基準 | 補正版（C） | `d7a1edb63e8acab062eb24cc52fb137a610ffc8a94243c7a75f42c89e13f5451` |

両エンジンと対局実行器で用いた[規則セット](../../rules/chu-shogi.md#第10章ローカルルール)は`lishogi`で、規則コードは`L1,L2,P0,P3,R1,E1,E3`である。
両エンジンとも1スレッドで、置換表（`USI_Hash`）には256 MiBを割り当てた。
投了と相手の手番中の先読みは無効にし、4,096手に達しない限り規則上の終局まで指した。
コマンドで省略した設定も含め、`--run-dir`で指定した保存先の`manifest.json`で確認した。

## 環境

2026年12月18日にIntel Core Ultra 7 265KF（物理・論理ともに20コア、メモリ30.9 GiB）で測定した。
対局には12〜18番のコアを使い、同時に最大7局を進めた。
ほかの測定と並行したため、開始時の空きメモリに応じて同時に進める対局数の上限を決めた。
同じ計算資源を使うほかの測定の影響を受けるため、対局実行器の経過時間は記録にとどめ、探索速度の比較には使わない。

開始手順の生成に使う乱数の種を`6831000000000`とし、初期局面から無作為に8〜12手進めた。
同じ開始手順で先後を入れ替えた2局を1ペアとした。
固定局数で棋力差を推定するため、途中の成績にかかわらず200ペアすべてを指した。
先後の対局数をそろえるため、4,096手で打ち切った局があれば同じペアの2局を集計から除いた。

## 結果

候補の勝ちを1点、引き分けを0.5点、負けを0点とし、有効なペアごとに2局の平均得点を求めた。
同じ開始手順から指した2局の結果には相関があり得るため、ペアの平均得点を観測単位として得点率と95%信頼区間を求め、得点率と区間の両端をそれぞれ[棋力差に換算した](../../guides/sprt.md#統計的手続き)。
棋力差の単位はEloで、正の値は候補が強いことを示す。

表のペンタノミアル度数は、候補の2局の合計得点が0点、0.5点、1点、1.5点、2点だったペアの数をこの順に並べたものである。

| 項目 | 結果 |
|---|---|
| ペア数 | 有効200（400局）、破棄0 |
| 候補の成績 | 130勝269敗1分、得点率32.63% |
| ペンタノミアル度数 | `[89, 1, 90, 0, 20]` |
| 棋力差と95%信頼区間 | −126.0 Elo（−163.2〜−91.4 Elo） |
| [エンジン異常](../../guides/sprt.md#異常時の裁定) | 不正着手、クラッシュ、応答タイムアウト、時間切れ、拒否着手はいずれも0件 |
| 対局実行器の経過時間（並行した時間は1回だけ計上） | 815.4秒 |

第171ペア第1局で、候補は自分の5手番連続で深さ1を読み終える前に2万ノードに達した。
開始手順を含めた手数と着手は順に、339手目の`2i2h`、341手目の`12h12g`、343手目の`10h10g`、345手目の`2h2g`、347手目の`12g12f`である。
いずれも深さ1を読み終えたときの評価値は得られなかったが、候補は合法手を返した。
この対局は手数の上限に達する前に終わったため、勝敗の集計に含めた。

## 結論

基準のCに対する候補のSLOW2B8の棋力差は−126.0 Eloと推定された。
95%信頼区間の上限も0を下回り、この条件では補正版のCが勝ち越した。
