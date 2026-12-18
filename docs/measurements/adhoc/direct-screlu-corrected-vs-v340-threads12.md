# direct-screlu-corrected-vs-v340-threads12

## 目的

[1スレッドの長時間対局](../direct-screlu-evaluation/direct-screlu-evaluation-corrected-ltc.md)では、旧系列の評価関数の序中盤の点数を補正した版（補正版）が、minase 3.4.0で標準だった第3世代の評価関数に勝ち越した。
[並列探索](../../plans/archived/lazy-smp.md)では、各スレッドで探索する処理をワーカーと呼ぶ。
複数のワーカーが探索結果を共有し、主ワーカーが選んだ手に代えて[補助ワーカーの手を採用することもある](direct-screlu-worker-results.md)。
そこで、両者を12スレッドにした短時間対局でも補正版が勝ち越すかを調べた。
併せて、1スレッドの対局で見られた駒配置の偏りが残るかも確かめた。
この対局では両者のスレッド数が同じなので、スレッド数を増やす効果は測れない。

## コマンドライン

[対局実行器](../../guides/sprt.md)はminase 3.4.0で、SHA-256は`84647d24cf215c67d4213d7be47c5191b48c8b568d056c7d1cdfd9696cc8effb`である。
対局実行器にエンジンのスレッド数を指定する機能はないため、対局する両エンジンについて、専用の作業ツリーで[既定のスレッド数だけを変えてビルドした](direct-screlu-corrected-vs-v340-threads12/build.sh)。
この変更が1スレッドでの探索に影響していないかを確かめるため、[補正版と第3世代が1スレッドで対局した400局](../direct-screlu-evaluation/direct-screlu-evaluation-placement-corrected.md)の先頭3ペアから、各局の64手後または145手後を取った。
[1スレッドを明示した探索](direct-screlu-corrected-vs-v340-threads12/verify.py)で、読む局面数を8万に制限したところ、両者とも6局面すべてで通常版と測定用の実行ファイルの探索結果が一致した。
実行ごとに変動する経過時間と毎秒の探索局面数は比較から除いた。

以下は、対局記録を置く主作業ツリーのルートから実行する。
この作業機では、`compute`で起動した処理にメモリ使用量の上限を設ける。

```bash
set -euo pipefail
src=$PWD/data/worktrees/direct-screlu-search-coefficients/docs/measurements/adhoc/direct-screlu-corrected-vs-v340-threads12
compute /usr/bin/bash "$src/build.sh"
compute taskset -c 5-16 python3 -I "$src/verify.py"
compute taskset -c 0-16 data/strength-20261213/runner-3.4.0/minase match run \
  --run-dir data/matches/direct-screlu-corrected-vs-v340-threads12 --seed 6813013000000 \
  --candidate "/home/stepney141/board-games/minase/data/worktrees/direct-screlu-corrected-vs-v340-threads12-candidate/target/release/minase --protocol usi" \
  --candidate-option EvalFile=/home/stepney141/board-games/minase/data/direct-screlu-evaluation/d7a1edb63e8acab062eb24cc52fb137a610ffc8a94243c7a75f42c89e13f5451.bin \
  --candidate-hash 2048 \
  --baseline "/home/stepney141/board-games/minase/data/worktrees/direct-screlu-corrected-vs-v340-threads12-baseline/target/release/minase --protocol usi" \
  --baseline-option EvalFile=/mnt/synology_nas/minase/nnue/nets/415020879b9086772acb168397dfa406a1432350c151f87b635b3f271153d1a9.bin \
  --baseline-hash 2048 \
  --rules lishogi \
  --each time=10000+100 \
  --concurrency 1 \
  elo --pairs 100
```

100ペアを測定中の2026年12月14日、作業機が停止した。
86ペア分の対局記録と測定条件を記録した`manifest.json`を退避し、各ペアの番号、両局の終局理由、両エンジンと重みのSHA-256を確認した。
再起動後、同じ対局実行器で次のコマンドを実行した。

```bash
compute taskset -c 0-16 data/strength-20261213/runner-3.4.0/minase match run \
  --resume data/matches/direct-screlu-corrected-vs-v340-threads12
```

再開時に実行器または測定機が変わったという通知が出た。
実行ごとの環境を記録した`invocations.json`を比べると、OSが報告したメモリ容量だけが33,218,797,568バイトから33,218,805,760バイトに変わっていた。
開始手順のシードや目標ペア数は変えず、保存済みの86ペアを読み込んで87ペア目から続けた。
測定後にも再開前の86ファイルと`manifest.json`のSHA-256が退避時と一致することを確認した。

保存済みの対局結果を集計する`minase match report`は[測定機の記録に差がある場合](../../../crates/minase/src/bin/minase/match_report/run_dir.rs)に集計を拒む。
さらに[途中で中断した記録も処理速度の比較から除く](../../../crates/minase/src/bin/minase/match_report/report.rs)ため、この測定から処理速度を推定しなかった。
そこで、[各ペアの勝敗を数え直し](direct-screlu-corrected-vs-v340-threads12/audit.py)、全体の得点分布とレーティング差を`match run`の出力と照合した。
各手の消費時間を積算し、[残り時間も検算した](direct-screlu-corrected-vs-v340-threads12/clockrecompute.py)。

```bash
python3 -I "$src/audit.py" data/matches/direct-screlu-corrected-vs-v340-threads12
python3 -I "$src/clockrecompute.py" direct-screlu-corrected-vs-v340-threads12 100
```

[駒配置を比べた測定](../direct-screlu-evaluation/direct-screlu-evaluation-placement.md#駒配置の距離)と同じく、開始手順を含めて20手後から156手後まで4手ごとに、成っていない21駒種の分布を調べた。
手数は20〜59手、60〜99手、100〜159手の3つの帯に分けた。
レーティング2,000以上の人間、HaChu、minaseの強化学習版`c0032`を参照先とした。
駒種、手数帯、参照先の群ごとに、対局した各エンジンと参照先との間で、各升での出現割合の差の絶対値を合計して2で割った値（総変動距離）を求めた。
この値を21駒種、3手数帯、3群で平均した $M$ が大きいほど、参照先から離れている。
100ペアから復元抽出で100ペアを選ぶ試行を1,000回繰り返した。
各回で同じ組の補正版と第3世代を比べ、補正版の $M$ から第3世代の $M$ を引いた値の2.5パーセンタイルと97.5パーセンタイルを区間の両端とした。

```bash
compute env OPENBLAS_NUM_THREADS=1 python3 -I - direct-screlu-corrected-vs-v340-threads12 100 <<'PY'
import runpy
import sys
import numpy as np

p = runpy.run_path("docs/measurements/nnue-outcome-regression/nnue-outcome-regression-fit/placement_distance.py")
m = p["Distance"](p["load_counts"]("data"))
n = int(sys.argv[2])
ids, _, a, b = p["load_run"]("data", sys.argv[1])
assert np.array_equal(ids, np.arange(1, n + 1))
for team in (a, b):
    tv = m.tv(team.sum(axis=0))
    assert tv.shape == (3, 3, 21) and np.isfinite(tv).all()
    print(tv.mean(), tv.mean(axis=(1, 2)))
print(m.m(a.sum(axis=0)) - m.m(b.sum(axis=0)))
print(p["interval"](p["bootstrap_difference"](m, b, a))[:2])
PY
```

## エンジン

候補は[直接出力に対応した評価関数](../direct-screlu-evaluation/direct-screlu-evaluation-compatibility.md)に補正版の重みを指定した。
基準はv3.4.0の通常探索に第3世代の重みを指定した。
両コミットで通常のαβ探索の実装は共通だが、[評価関数が変わると同点の手を並べる順も変わり得る](../../adr/archive/use-the-selected-direct-network-for-play-and-search-comparisons.md)。
下表の実行ファイルをビルドする際には、`crates/minase/src/search/mod.rs`の`DEFAULT_THREADS`を1から12へ変更した。

| 役割 | 元のコミット | 実行ファイルのSHA-256 | 重みのSHA-256 |
|---|---|---|---|
| 補正版 | `e057548780ba86738fd1c25bcd67ab24b49b7430` | `797747241c52c1909170c5a6ff272cb0d0d92ed58b5cc0d34d1d47e43d2eb9aa` | `d7a1edb63e8acab062eb24cc52fb137a610ffc8a94243c7a75f42c89e13f5451` |
| 第3世代 | `f4f03a344d6811dc07ab7960f8bb1f944767b31b` | `eda22d9c86ff30fb0ea982adbdf6ebfa544618354ceb3dbe354f1c2db7677853` | `415020879b9086772acb168397dfa406a1432350c151f87b635b3f271153d1a9` |

## 環境

2026年12月14日にIntel Core Ultra 7 265KF（物理20コア、メモリ30.9 GiB）で測定した。
対局実行器と両エンジンには論理コア0〜16番を割り当て、両者とも12スレッド、置換表2,048 MiBで1局ずつ進めた。
規則セットは`lishogi`で、[規則コード](../../rules/chu-shogi.md#第10章ローカルルール)は`L1,L2,P0,P3,R1,E1,E3`である。
相手の手番での先読みと投了を無効にし、持ち時間を10秒、1手ごとの加算を0.1秒、手数の上限を4,096手とした。
各ペアの開始手順を決める乱数の基本シードを`6813013000000`に固定し、同じ開始手順で先後を入れ替えた2局を1ペアとした。

測定中は同じ作業機でビルドや局面の再生も行った。
再開後はこの測定に伴う検査と局面の解析を17〜19番のコアに限定した。
ただし、別の作業で起動したコンパイラが対局と同じコアを使える時間帯があった。
再起動の前後では開始手順も異なるため、成績や所要時間の変化を作業機の負荷だけには帰せない。

## 結果

得点率は勝ちを1点、引き分けを0.5点として求めた。
100ペアすべてが有効だったため、先後を入れ替えた2局を一組とする100組からレーティング差の95%信頼区間を計算した。
再開後だけの成績は14ペアと少ないので、勝敗だけを示す。

| ペア番号 | 補正版の成績 |
|---|---:|
| 1〜86 | 100勝72敗0分 |
| 87〜100 | 14勝14敗0分 |
| 1〜100 | 114勝86敗0分 |

補正版の得点率は0.5700で、レーティング差は+49.0 Elo（95%信頼区間 +3.4〜+96.2 Elo）だった。
補正版の1ペアの合計得点が0、0.5、1、1.5、2点だったペア数は、順に16、0、54、0、30だった。
打ち切りによる破棄、不正着手、クラッシュ、応答タイムアウト、時間切れ、拒否着手はいずれも0件だった。
[対局実行器が記録した有効実行時間](../../../crates/minase/src/bin/minase/match_runner/storage.rs)は累計13,222.9秒である。
作業機の停止中や、停止前にペアの結果を保存できなかった時間は含まない。

思考時間は対局実行器が測った経過時間である。
終局時の残り時間は最後に指した手の加算も含む。
完了した最後の反復の深さを着手ごとに平均し、深さ1を完了できなかった手はこの平均から除いた。
予定した思考時間を目安に終了した手を`soft`、時間切れを避けるための上限に達して探索を止めた手を`hard`として集計した。

### 有効ペアの時間と深さ

| 役割 | 対局数 | 総思考時間（秒） | 終局時の残り時間の合計（秒） | 1局当たりの残り時間（秒） |
|---|---:|---:|---:|---:|
| 補正版 | 200 | 6,507.488 | 145.012 | 0.725 |
| 第3世代 | 200 | 6,523.525 | 127.575 | 0.638 |

| 役割 | 着手数 | 深さ1未完了 | 平均深さ（手） | 平均思考時間（ミリ秒） | `hard` | `soft` |
|---|---:|---:|---:|---:|---:|---:|
| 補正版 | 46,525 | 0 | 16.85 | 139.87 | 2,229 | 44,296 |
| 第3世代 | 46,511 | 0 | 17.22 | 140.26 | 1,689 | 44,822 |

### 同じ対局での駒配置

補正版と第3世代の $M$ はそれぞれ0.3941、0.2817で、差は+0.1124（95%区間 +0.1061〜+0.1181）だった。
人間の上位者だけを参照した総変動距離も、補正版で0.3742、第3世代で0.2950となった。
補正版は第3世代を相手にし、第3世代は補正版を相手にしているため、評価関数を替えた効果と相手の指し方の影響は分離できない。

## 結論

両者とも12スレッドを使う短時間の対局で、補正版が第3世代に勝ち越し、レーティング差の95%信頼区間の下限も0を上回った。
補正版の駒配置は、同じ対局で指した第3世代よりも参照先の3群から離れていた。
今回は補正版の採用後の追加測定であり、1スレッド同士の検定には成績を合算していない。
