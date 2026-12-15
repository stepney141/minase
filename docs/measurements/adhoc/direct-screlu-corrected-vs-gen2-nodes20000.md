# direct-screlu-corrected-vs-gen2-nodes20000

## 目的

[世代間の比較](direct-screlu-generation-matches.md)の一環として、探索速度の影響を抑えて評価関数の差を調べた。
1手に読む局面数を2万ノードにそろえ、補正版を候補、第2世代を基準として両者の棋力を比べた。

## コマンドライン

対局記録と重みがある元の作業ツリーのルートから実行する。
[世代間の比較の手順](direct-screlu-generation-matches.md#コマンドライン)に従い、基準の重みの入力特徴量名を変更する。
候補には旧系列の評価関数で序中盤の駒位置の点数を調整した[補正版](../../adr/use-the-selected-direct-network-for-play-and-search-comparisons.md)を使う。
対局実行器はminase 3.4.0で、実行ファイルのSHA-256は`84647d24cf215c67d4213d7be47c5191b48c8b568d056c7d1cdfd9696cc8effb`である。
`compute`は測定機でメモリ使用量を制限するコマンドである。
指定したコミットのビルドはオフラインで最大4ジョブとし、`match report`で結果を確認する。
`EvalFile`には、下表のSHA-256と一致する重みを置いたパスを指定する。

```bash
set -euo pipefail
test ! -e data/matches/direct-screlu-corrected-vs-gen2-nodes20000
compute env CARGO_BUILD_JOBS=4 CARGO_NET_OFFLINE=true taskset -c 18 data/strength-20261213/runner-3.4.0/minase match run \
  --run-dir data/matches/direct-screlu-corrected-vs-gen2-nodes20000 --seed 6813004000000 \
  --candidate commit:e057548780ba86738fd1c25bcd67ab24b49b7430 \
  --candidate-option EvalFile="$PWD/data/direct-screlu-evaluation/d7a1edb63e8acab062eb24cc52fb137a610ffc8a94243c7a75f42c89e13f5451.bin" \
  --baseline commit:e057548780ba86738fd1c25bcd67ab24b49b7430 \
  --baseline-option EvalFile="$PWD/data/strength-20261213/resume-20261214/generation-matches/6776a761bc6db3e118a65f2a0cc4d6889840040def989638d81cf142136b9573.bin" \
  --rules lishogi \
  --each nodes=20000 \
  --concurrency 1 \
  elo --pairs 200
compute data/strength-20261213/runner-3.4.0/minase match report --run-dir data/matches/direct-screlu-corrected-vs-gen2-nodes20000
```

## エンジン

両者ともコミット`e057548780ba86738fd1c25bcd67ab24b49b7430`を使い、評価関数の重みだけを替えた。
両エンジンの実行ファイルのSHA-256は`7c96519496e3dcb0e87c269a28eed76d7557aac361a9f237085c9eae6373f24d`である。

| 役割 | 評価関数 | 重みのSHA-256 |
|---|---|---|
| 候補 | 補正版 | `d7a1edb63e8acab062eb24cc52fb137a610ffc8a94243c7a75f42c89e13f5451` |
| 基準 | 第2世代 | `6776a761bc6db3e118a65f2a0cc4d6889840040def989638d81cf142136b9573` |

両者と対局実行器の[規則セット](../../rules/chu-shogi.md#第10章ローカルルール)は`lishogi`で、規則コードは`L1,L2,P0,P3,R1,E1,E3`である。
両者とも1スレッドで、置換表（`USI_Hash`）は256 MiBとした。
投了と相手の手番中の先読みは無効にした。

## 環境

2026年12月15日から2026年12月16日にかけて、Intel(R) Core(TM) Ultra 7 265KF（物理・論理ともに20コア、メモリ30.9 GiB）で測定した。
対局には18番のコアを使い、1局ずつ指した。
ほかの測定と並行したため、以下の経過時間は記録にとどめ、探索速度の比較には使わない。

開始手順の生成に使う乱数の種を`6813004000000`とし、同じ手順で初期局面から進めた後、先後を入れ替えて指す2局を1ペアとした。
勝敗にかかわらず200ペアを指した。
少なくとも1局を4,096手で打ち切った場合はペアを破棄し、両局とも集計から除いた。

## 結果

候補の勝ちを1点、引き分けを0.5点、負けを0点とし、有効なペアごとに2局の平均得点を求めた。
[この平均得点を観測単位として、得点率とその95%信頼区間を棋力差に換算した](../../guides/sprt.md#統計的手続き)。
ペンタノミアル度数は、候補の合計得点が0点、0.5点、1点、1.5点、2点だったペアの数をこの順に示す。

| 項目 | 結果 |
|---|---|
| ペア数 | 有効200、破棄0 |
| 候補の成績 | 321勝78敗1分、得点率80.38% |
| ペンタノミアル度数 | `[11, 0, 56, 1, 132]` |
| 棋力差と95%信頼区間 | +244.9 Elo（+203.0〜+294.1 Elo） |
| [エンジン異常](../../guides/sprt.md#異常時の裁定) | 不正着手0件、クラッシュ0件、応答タイムアウト0件、時間切れ0件、拒否着手0件 |
| 対局実行器の累計経過時間 | 4,924.2秒 |

## 結論

補正版から第2世代を引いた棋力差の推定値は+244.9 Eloで、95%信頼区間の下限も0を上回った。
