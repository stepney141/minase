# direct-screlu-corrected-vs-gen3-nodes20000

## 目的

[短い持ち時間での対局](../direct-screlu-evaluation/direct-screlu-evaluation-placement-corrected.md)では、駒の位置の点数を補正した旧系列の重み（補正版）が、従来の標準である第3世代の重みに勝ち越した。
ただし、[深さ15の固定局面](direct-screlu-throughput.md)では、1秒間に探索できる局面数も補正版のほうが約29%多かった。
両者が1手に読める局面数をそろえても補正版が勝ち越すかを確かめた。

[過去の診断](diag-v301fix-vs-v260-haitaka-rules-nodes20000.md)に合わせ、両エンジンに同じ1手20,000局面の上限を設定した。
探索速度の違いを除くための診断であり、[長時間の対局による採用の判断](../direct-screlu-evaluation/direct-screlu-evaluation-corrected-ltc.md)を終えた後に行った。

## コマンドライン

[対局実行器](../../guides/sprt.md)にはminase 3.4.0を使った。
実行ファイルのSHA-256は`84647d24cf215c67d4213d7be47c5191b48c8b568d056c7d1cdfd9696cc8effb`である。
対局記録がある主作業ツリーのルートで、次のコマンドを実行する。
最初のコマンドで200ペア指し、次のコマンドで実験用の作業ツリーにある`compare.py`を使って持ち時間をそろえた対局と照合する。

```bash
data/strength-20261213/runner-3.4.0/minase match run \
  --run-dir data/matches/direct-screlu-corrected-vs-gen3-nodes20000 \
  --seed 6813004000000 \
  --candidate commit:e057548780ba86738fd1c25bcd67ab24b49b7430 \
  --candidate-option EvalFile=/home/stepney141/board-games/minase/data/direct-screlu-evaluation/d7a1edb63e8acab062eb24cc52fb137a610ffc8a94243c7a75f42c89e13f5451.bin \
  --baseline commit:e057548780ba86738fd1c25bcd67ab24b49b7430 \
  --baseline-option EvalFile=/mnt/synology_nas/minase/nnue/nets/415020879b9086772acb168397dfa406a1432350c151f87b635b3f271153d1a9.bin \
  --rules lishogi \
  --each nodes=20000 \
  --concurrency 10 elo --pairs 200
taskset -c 19 python3 -I data/worktrees/direct-screlu-evaluation/docs/measurements/adhoc/direct-screlu-corrected-vs-gen3-nodes20000/compare.py \
  data/matches/direct-screlu-evaluation-placement-corrected \
  data/matches/direct-screlu-corrected-vs-gen3-nodes20000
```

## エンジン

両者のコミットは`e057548780ba86738fd1c25bcd67ab24b49b7430`で、実行ファイルのSHA-256は`7c96519496e3dcb0e87c269a28eed76d7557aac361a9f237085c9eae6373f24d`である。
対局実行器が`manifest.json`に記録した重みファイル全体のSHA-256は、[短時間対局](../direct-screlu-evaluation/direct-screlu-evaluation-placement-corrected.md#エンジン)と同じだった。

| 役割 | 評価関数 | `network_sha256` |
|---|---|---|
| 候補 | 補正版 | `d7a1edb63e8acab062eb24cc52fb137a610ffc8a94243c7a75f42c89e13f5451` |
| 基準 | 第3世代 | `415020879b9086772acb168397dfa406a1432350c151f87b635b3f271153d1a9` |

規則セットは対局サイトlishogiに合わせた`lishogi`とし、両者とも探索は1スレッド、置換表（`USI_Hash`）は256 MBで、相手の手番での先読みは使わなかった。
開始手順の生成にはシード`6813004000000`を使い、同じ手順から先後を入れ替えた2局を1ペアとした。
手数上限は4,096手とし、200ペア指した。

## 環境

2026年12月14日にIntel Core Ultra 7 265KF（物理20コア、論理20コア、メモリ30.9 GiB）の作業機で10局ずつ並行して実行した。
同じ作業機で別に稼働する常駐の対局エンジンに余力を残すため、同時対局数を物理コア数の半分に抑えた。
今回の作業では、この対局と並行してビルドや別の棋力測定は行わなかった。
対局実行器がペアの結果を報告するたびに、作業機全体で利用可能なメモリの推定値（`/proc/meminfo`の`MemAvailable`）を記録した。
200回の観測で、最小値は16.29 GiBだった。

## 結果

勝ちを1点、引き分けを0.5点、負けを0点とした。
ペンタノミアル度数は、候補の合計得点が0、0.5、1、1.5、2となったペアの数を順に並べたものである。
どちらかの対局が4,096手で打ち切られたペアは勝敗の集計から除いた。
[保存した対局記録からの再集計](./direct-screlu-corrected-vs-gen3-nodes20000/compare.py)では、各ペアの合計得点を2で割り、有効ペア全体での平均をレーティング差に換算した。
標準誤差は、換算前の値の偏差平方和の平方根を有効ペア数で割って求めた。
平均に標準誤差の1.96倍を足し引きしてから換算し、95%信頼区間とした。

| 項目 | 結果 |
|---|---|
| 有効ペアと破棄ペア | 有効200、破棄0 |
| 補正版の勝敗と得点率 | 243勝156敗1分、得点率0.60875 |
| ペンタノミアル度数 | `[25, 0, 106, 1, 68]` |
| レーティング差と95%信頼区間 | +76.8 Elo（+44.6〜+110.3 Elo） |
| [エンジン異常](../../guides/sprt.md#異常時の裁定) | 不正着手、クラッシュ、応答タイムアウト、時間切れ（`time_forfeits`）、拒否着手はすべて0件 |
| 対局全体の経過時間 | 548.3秒 |

各着手でエンジンが最終的に報告した探索の深さは、補正版の82,125手で平均10.67手、第3世代の82,081手で平均10.36手だった。
両者の全着手で、停止理由は指定した探索局面数の上限に達したことを表す`nodes`だった。
各エンジンがプロセッサを使った時間の合計を、対局実行器の記録から求めた。
着手数で割ると1手あたり補正版で25.10ミリ秒、第3世代で28.59ミリ秒だった。
これには対局ごとのエンジンの起動処理も含む。

[持ち時間10秒、1手0.1秒加算の対局](../direct-screlu-evaluation/direct-screlu-evaluation-placement-corrected.md)と照合すると、全200ペアで開始手順、先後、両エンジンに渡した乱数のシードが一致した。
両条件で対局実行器の設定ファイル`manifest.json`を比較し、思考の制限だけが異なることも確認した。
各ペアで補正版の合計得点を2で割り、探索局面数をそろえたときの値から持ち時間をそろえたときの値を引いた。
差は63ペアで正、62ペアで負、75ペアで0となった。
差の標本標準偏差をペア数の平方根で割った値を標準誤差とし、平均にその1.96倍を足し引きして95%信頼区間を求めた。

| 持ち時間をそろえた得点率 | 探索局面数をそろえた得点率 | 差 | 差の標準誤差 | 差の95%信頼区間 |
|---:|---:|---:|---:|---:|
| 0.60375 | 0.60875 | +0.0050 | 0.0349 | −0.0634〜+0.0734 |

## 結論

補正版は1手の探索局面数に同じ上限を設けても第3世代に勝ち越した。
したがって、持ち時間をそろえたときに補正版が多くの局面を読めることだけでは、この相手への優位を説明できない。
探索局面数をそろえたときの成績差には、評価値自体の違いと、それが枝刈りや指し手の順序に及ぼす影響の両方が含まれる。
持ち時間をそろえたときとの得点率の差は95%信頼区間が0を含み、2条件で探索の深さも異なるため、速度向上の寄与がどれくらいかは分からない。
