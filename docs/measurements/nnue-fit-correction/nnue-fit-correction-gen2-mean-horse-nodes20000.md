# 第2世代の評価関数で未成の龍馬の補正量を全升でそろえた重みと補正前の重みを比べる

## 目的

第2世代の評価関数で、学習後に駒の種類と位置に応じた点数を補正すると勝ちやすくなるかを調べた。
補正前の重みを基準とし、升ごとに点数を補正した上で、未成の龍馬だけ補正量を全升でそろえた重みを候補とした。

## コマンドライン

対局実行器としてminase 3.4.0を使い、各局の結果を保存した。着手を選ぶエンジンの版は後述する。対局実行器のSHA-256は`84647d24cf215c67d4213d7be47c5191b48c8b568d056c7d1cdfd9696cc8effb`である。
[補正した重みの配置手順](nnue-fit-correction-matches.md#コマンドライン)に従い、補正結果の保存先を示す環境変数`MINASE_FIT_RUNS`を指定する。
この記録を含むリポジトリのルートからBashで実行する。作業機ではメモリ使用量を制限するコマンド`compute`を使った。

```bash
set -euo pipefail
fit=${MINASE_FIT_RUNS:?}
nets=$fit/networks
runner=$fit/source34/target/release/minase
echo "84647d24cf215c67d4213d7be47c5191b48c8b568d056c7d1cdfd9696cc8effb  $runner" | sha256sum -c
echo "e40a2bcc03ec6452e23892542932d1e80be91a228f1cd14fb843273fc141e0d7  $nets/e40a2bcc03ec6452e23892542932d1e80be91a228f1cd14fb843273fc141e0d7.bin" | sha256sum -c
echo "6776a761bc6db3e118a65f2a0cc4d6889840040def989638d81cf142136b9573  $nets/6776a761bc6db3e118a65f2a0cc4d6889840040def989638d81cf142136b9573.bin" | sha256sum -c
test ! -e data/matches/nnue-fit-correction-gen2-mean-horse-nodes20000
test ! -e data/matches/nnue-fit-correction-gen2-mean-horse-nodes20000.log
compute env SOURCE_DATE_EPOCH=1797449176 CARGO_BUILD_JOBS=4 CARGO_NET_OFFLINE=true taskset -c 0-16 "$runner" match run \
  --run-dir data/matches/nnue-fit-correction-gen2-mean-horse-nodes20000 --seed 6813210000000 \
  --candidate commit:00e498ebf8e5a5330e6feebcedfdc94e069cb472 \
  --candidate-option EvalFile="$nets/e40a2bcc03ec6452e23892542932d1e80be91a228f1cd14fb843273fc141e0d7.bin" \
  --baseline commit:00e498ebf8e5a5330e6feebcedfdc94e069cb472 \
  --baseline-option EvalFile="$nets/6776a761bc6db3e118a65f2a0cc4d6889840040def989638d81cf142136b9573.bin" \
  --rules lishogi \
  --each nodes=20000 \
  --concurrency 10 \
  elo --pairs 200 >data/matches/nnue-fit-correction-gen2-mean-horse-nodes20000.log 2>&1
sed -n '/^summary: /,$p' data/matches/nnue-fit-correction-gen2-mean-horse-nodes20000.log
echo "03c95c2fc67f48a10dcd9f2f72198e7281516d62b26e903bd1f6900b15548d3e  target/match-cache/00e498ebf8e5a5330e6feebcedfdc94e069cb472/minase" | sha256sum -c
```

[世代別の全6比較の集計手順](nnue-fit-correction-matches.md#コマンドライン)に従い、得点分布と得点率の区間を求め、飛車と角行の働きを調べた。
人間の上位者との駒配置の比較には、別途用意した[参照分布](../adhoc/piece-placement-census.md)を使った。

## エンジン

両者ともminase v3.6.0の同一の実行ファイルを使い、[補正結果の記録](nnue-fit-correction-replay/gen2.json)に示した重みだけを`EvalFile`で切り替えた。
重みを替えた効果を測るため、探索係数はどの比較でも両者とも第3世代用にそろえた。規則は[`lishogi`](../../rules/chu-shogi.md#第10章ローカルルール)の`L1,L2,P0,P3,R1,E1,E3`とした。

| 役割 | コミット | 実行ファイルのSHA-256 | 重みのSHA-256 |
|---|---|---|---|
| 候補 | `00e498ebf8e5a5330e6feebcedfdc94e069cb472` | `03c95c2fc67f48a10dcd9f2f72198e7281516d62b26e903bd1f6900b15548d3e` | `e40a2bcc03ec6452e23892542932d1e80be91a228f1cd14fb843273fc141e0d7` |
| 基準 | `00e498ebf8e5a5330e6feebcedfdc94e069cb472` | `03c95c2fc67f48a10dcd9f2f72198e7281516d62b26e903bd1f6900b15548d3e` | `6776a761bc6db3e118a65f2a0cc4d6889840040def989638d81cf142136b9573` |

## 環境

2026年12月19日にIntel Core Ultra 7 265KF（物理・論理ともに20コア、主記憶30.9 GiB）で測定した。
0〜16番のコアを使い、同時に最大10局を進めた。
両者とも1スレッドで動かし、置換表の大きさ（`USI_Hash`）を256 MiBに設定した。投了と相手の手番での先読みを無効にした。

持ち時間は設けず、両者とも1手あたりの上限を2万ノードとした。
乱数の種`6813210000000`で作った開始手順200組を使い、各手順から先後を入れ替えた2局を1ペアとした。
片方でも4,096手の上限に達したペアは勝敗の集計から除いた。

途中の成績で測定を止めず、全200ペアを指し終えてから得点率を集計した。
この測定中にほかの棋力測定は行わなかった。集計や資料の検査には対局と重ならない19番のコアを割り当てた。
作業機で利用可能なメモリの推定値（Linuxの`MemAvailable`）をペアごとに記録した。200回の観測で最小8.05 GiBだった。

## 結果

候補の勝ちを1点、引き分けを0.5点、負けを0点として、有効ペアでの候補の総得点を、そのペアに含まれる総対局数で割って得点率を求めた。
保存した対局から数え直した得点分布は、対局実行器の`match run`が終了時に出力した集計と一致した。

ペンタノミアル度数は、候補の1ペアでの合計点ごとのペア数である。0、0.5、1、1.5、2点の順に示す。

| 項目 | 結果 |
|---|---|
| ペア数 | 有効199、破棄1 |
| 候補の勝敗と得点率 | 335勝61敗2分、84.42% |
| 得点率の同時信頼区間 | 79.96%〜88.89% |
| ペンタノミアル度数 | `[1, 1, 58, 1, 138]` |
| レーティング差と個別の95%信頼区間 | +293.6 Elo（+253.2〜+341.8 Elo） |
| エンジン異常 | 不正着手0件、クラッシュ0件、応答タイムアウト0件、時間切れ0件、拒否着手0件 |
| 経過時間（`active_wall_time_ns`を秒に換算） | 595.3秒 |

得点率の同時信頼区間には、[6比較に対するボンフェローニ補正](nnue-fit-correction-matches.md#結果)を用いた。レーティング差の区間は、対局実行器がこの比較だけに対して同じ信頼水準で求めた。
第200ペアでは、候補が先手の局だけが手数上限に達し、後手の局は候補の勝ちで決着した。表ではこのペアを除いた。
決着した局をすべて残し、打ち切った局だけを候補の負けまたは勝ちと仮定すると、全400局の得点率は84.25%〜84.50%となる。

第132ペア第2局の133手目では、基準側がノード数の上限で探索を終え、評価値を記録しないまま `12i12h` を指した。対局は448手で候補が勝った。着手は合法で、対局実行器が受理しているので、勝敗と駒の働きの集計にはこの対局も含めた。

全400局で、[飛車か角行の働きが限られた局](../adhoc/direct-screlu-piece-mobility.md)を数えた。安全な移動先がなく、敵駒に利かず、狙われた味方の駒も守らない状態が長く続いた局は候補で68局、基準で66局だった。
人間の上位者との[駒配置の総変動距離](../adhoc/piece-placement-census.md)は、小さいほど人間に近い配置を示す。3区間と21駒種について平均すると、候補で0.2457、基準で0.2910だった。
160手目までに敵駒を取った角行は503枚から313枚に減った。

## 結論

第2世代で未成の龍馬だけ補正量をそろえた場合も、得点率の同時信頼区間の下端は50%を超えた。飛車か角行の働きが限られた局は補正前後で2局しか違わなかった。
