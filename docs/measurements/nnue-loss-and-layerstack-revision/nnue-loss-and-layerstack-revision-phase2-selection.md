# フェーズ2：QuarterPairwiseと第1全結合層の鏡映共有の実装および43巻選別

## 目的

本章の目的は、[設計書](../../plans/archived/nnue-loss-and-layerstack-revision.md)のフェーズ2として、`LayerStack`構造の第1全結合層（以下`L1`）へ入力する要素積を盤面鏡映の重み共有（以下`QuarterPairwise`と鏡映畳み込み）へ置き換え、速度比較および対局選別によって採用の可否を決めることである。
直前の[フェーズ1選別記録](nnue-loss-and-layerstack-revision-phase1-selection.md)では、`lishogi`規則コード組の129巻教師から選んだ43巻上でKullback-Leibler（以下`KL`）情報量、センチポーン（歩兵1枚の100分の1、以下`cp`）で表す教師勝率尺度`K_t = 1,039.58 cp`、および出力除数`m = 11`を組み合わせた`C1d_43`が基準`P1*`に定まった。
従来の`Pairwise`要素積は半幅`H = 256`の特徴変換出力を前後に2等分して128個ずつ掛け合わせており、先後両視点を合わせた`L1`の入力幅は256次元だった。
対照的に`QuarterPairwise`では、各視点の`H = 256`次元を4等分の64次元ごとに区切り、第1区画と第2区画の積を128で割った値と盤面鏡映側にあたる第3区画と第4区画の積を128で割った値とを足し合わせるため、鏡映の組で重みを共有したまま先後両視点の`L1`入力幅を128次元へ半減できる。
設計書の採否基準では、候補`C2_43`が性能コア固定の交互5回計測で直前基準`P1*`に対し毎秒ノード数（以下`nps`）の中央値比0.98以上を満たさなければならない。
さらに、400ペア固定の短時間対局（Short Time Control、以下`STC`）で点推定+5.0 Eloを上回った場合に限り`P2* = C2_43`として残し、満たさなければ作業ツリーのコードを変更前の状態へ戻して`P2* = P1*`とする。

## コマンドライン

本実験では、実装と等価性検査、1巻試走、43巻の本学習`C2_43`、静的評価の重回帰、性能コア固定の速度比較、および400ペアSTC選別を順に実行した。
[速度比較スクリプト](../../../scripts/bench/bench_compare.py)はすべての版に同じ評価関数ファイルを渡す仕様であり、旧形式の`.bin`を読む基準版`P1*`と新形式の`QuarterPairwise`を読む候補版`C2_43`を直接は比べられない。
そのため、[付随する2版速度比較スクリプト](nnue-loss-and-layerstack-revision-phase2-selection/bench_two_nets.py)を本計測の配下に置き、評価関数ファイルだけを版ごとに指定する形で、交互5回計測および中央値集計の既存関数をそのまま呼び出した。
また、静的評価の重回帰には[フェーズ0の付随スクリプト](nnue-loss-and-layerstack-revision-phase0-jcsa30/static_regression.py)に候補バイナリ、規則`lishogi`、および`C2_43`のネットを渡して実行した。

```console
# 43巻学習 C2_43
systemd-run --user --scope -p MemoryMax=20G -p MemorySwapMax=0 \
  data/worktrees/nnue-loss-and-layerstack-revision/target/release/minase-trainer nnue train layerstack \
  --data data/nnue-generation-iteration/gen-3/teacher/book-0.mnsd ... data/nnue-generation-iteration/gen-3/teacher/book-126.mnsd \
  --rules lishogi --loss kl --fv-scale 11 --teacher-cp-per-logit 1039.58 \
  --buckets 1 --lambda 1.0 --batch 16384 --batches-per-superbatch 3187 --superbatches 8 \
  --lr-schedule cosine:8:0.027 --validation-superbatches 1 --seed 2026120701 \
  --device cuda --threads 16 --output-dir data/nnue-loss-and-layerstack-revision/c2-43

# 性能コア（論理CPU 3）固定の5回交互速度比較
taskset -c 3 python3 \
  docs/measurements/nnue-loss-and-layerstack-revision/nnue-loss-and-layerstack-revision-phase2-selection/bench_two_nets.py \
  --parent-bin data/nnue-loss-and-layerstack-revision/pre-phase2-minase \
  --parent-net /mnt/synology_nas/minase/nnue/nets/d225fc33274b01396022c7995e9e02e4acf576e5bd447db6271987cf249d74c3.bin \
  --candidate-bin data/worktrees/nnue-loss-and-layerstack-revision/target/release/minase \
  --candidate-net /mnt/synology_nas/minase/nnue/nets/b65228a36eb939c5816fe81f41c307ce918e5014903f43d4b75c111a761701a7.bin \
  --rules lishogi --depth 5 --threads 1 --repetitions 3 --rounds 5

# 400ペア固定STC選別対局
data/worktrees/nnue-loss-and-layerstack-revision/target/release/minase match run \
  --run-dir data/matches/nnue-loss-and-layerstack-revision-phase2-c2-vs-p1 \
  --candidate commit:1aac191ef4ca86822d4a61349bb40a9ea21c5376 \
  --candidate-option EvalFile=/mnt/synology_nas/minase/nnue/nets/b65228a36eb939c5816fe81f41c307ce918e5014903f43d4b75c111a761701a7.bin \
  --baseline commit:3d039ce76a59640f3c0906df717d578ef0572de1 \
  --baseline-option EvalFile=/mnt/synology_nas/minase/nnue/nets/d225fc33274b01396022c7995e9e02e4acf576e5bd447db6271987cf249d74c3.bin \
  --rules lishogi --seed 20000000 --max-ply 4096 --each time=10000+100 elo --pairs 400
```

この手順により、比較対象のバイナリおよびネットが異なる構造形式であっても、計算環境や思考制限を揃えて計測できる。

## 環境

計算は作業機（Intel Core Ultra 7 265KF、物理20コア、RAM 30 GiB、NVIDIA GeForce RTX 3060 Ti、Linux）上で2026年12月10日に実行し、学習および比較の前にはほかの高負荷対局やGPU計算プロセスが動いていないことを確認した。
フェーズ2の実装はブランチ`nnue-loss-and-layerstack-revision`のコミット`1aac191ef4ca86822d4a61349bb40a9ea21c5376`で行い、基準側`P1*`には親コミット`3d039ce76a59640f3c0906df717d578ef0572de1`とネット`d225fc33274b01396022c7995e9e02e4acf576e5bd447db6271987cf249d74c3.bin`を用いた。
事前の`check-equivalence layerstack`検査では全21,207,241要素の最大絶対誤差が`KL`情報量による損失で`1.72e-8`、平均二乗誤差で`4.66e-9`となり、単体検査と統合検査のすべて、ならびに27件のGPU並列検査も通った。
GPU更新速度の計測では16,384局面の1更新あたり計算時間が9.96ミリ秒（毎秒1,654,517局面）となった。
続く教師1巻（`book-0.mnsd`）を用いた試走も1更新あたり9.66ミリ秒、最大常駐メモリ1.54 GiB、`status: "candidate"`、検証損失0.006424で完了し、フェーズ1の1更新あたり10.49ミリ秒に対して計算時間とメモリの双方に支障がないことを確かめた。
本番の43巻学習`C2_43`は5分42.82秒（最大常駐メモリ12.98 GiB、スワップ発生0回）で全25,496更新を完走し、`summary.json`の`status: "candidate"`と最終・最小検証損失比1.0000、およびUniversal Shogi Interface経由`bench depth 5`での異常0件を確認してから比較に進んだ。

## 結果

### 学習指標と静的評価の重回帰

候補`C2_43`は後段の非線形成分を大きく伸ばしたものの、検証損失、量子化誤差、および決定係数の各指標では基準`P1*`（`C1d_43`）を上回れなかった。
下表では[フェーズ1選別記録](nnue-loss-and-layerstack-revision-phase1-selection.md)と同じ[第3世代比較監査](../../audits/gen3-network-against-v2-6-0-2026-12-06.md)の固定局面集を用い、実数モデルと整数ネットの差の平均絶対誤差（Mean Absolute Error、以下`MAE`）および10,000局面標本における駒除去反転率を示す。
同じ固定局面集の詰み評価値を除く駒得差3,000 cp以上の4,366局面に対しては重回帰係数を並べ、相手王駒の周囲3升以内にある自軍の攻め駒1枚あたりの寄与`near`、位置点数表成分`L`と後段非線形成分`N`の内訳、および終局までの残り手数が10手減ることによる寄与`10ply`を比較する。

| 条件 | SHA-256先頭 | 最終検証損失 | 量子化`MAE`（cp） | 除去反転率 | 平均評価（cp） | `near`（cp） | `L` / `N`（cp） | `10ply`（cp） | 決定係数 `R^2` |
|---|---|---:|---:|---:|---:|---:|---|---:|---:|
| `P1*`（`C1d_43`、`Pairwise`） | `d225fc33` | 0.001608 | 9.16 | 0.241% | +7,019.86 | +55.48 | +16.47 / +39.02 | +65.43 | 0.9292 |
| `C2_43`（`QuarterPairwise`） | `b65228a3` | 0.001613 | 9.86 | 0.298% | +6,972.20 | +86.69 | +12.27 / +74.42 | +65.11 | 0.9259 |

静的回帰では`C2_43`の後段非線形成分`N`が+39.02 cpから+74.42 cpへ増えた一方、最終検証損失は0.001608から0.001613へ、量子化`MAE`は9.16 cpから9.86 cpへ、除去反転率は0.241%から0.298%へ、決定係数`R^2`は0.9292から0.9259へといずれもわずかに後退した。
なお、詰み評価値を含む駒得差3,000 cp以上の全4,621局面で測った`C2_43`の回帰値も`near`が+100.28 cp（`L = −6.96`, `N = +107.24`）、`10ply`が+69.50 cp、`R^2`が0.9283であり、王手周囲の非線形成分は高いものの説明力と量子化誤差の両面で改善が見られなかった。

### 性能コア固定での探索速度比較

性能コア固定の交互5回計測では、`C2_43`の`nps`中央値比が0.8521となり、設計書の通過基準である0.98を下回った。
論理CPU 3に固定して1スレッドで深さ5の`bench`を3反復ずつ測った結果を下表に示し、`nps`の幅には5回の最大値と最小値の差を中央値で割った割合を載せる。

| 版 | ネット | 探索ノード数 | 経過時間中央値 | 5回の値（nps） | `nps`中央値 | `nps`幅 |
|---|---|---:|---:|---|---:|---:|
| `P1*`（`3d039ce7`） | `d225fc33` | 68,572 | 0.055616秒 | 1,241,489 / 1,238,293 / 1,231,179 / 1,232,898 / 1,232,946 | 1,232,946 | 0.84% |
| `C2_43`（`1aac191e`） | `b65228a3` | 57,918 | 0.055130秒 | 1,056,550 / 1,012,642 / 1,050,563 / 1,036,886 / 1,053,279 | 1,050,563 | 4.18% |

`C2_43`はノード数比0.8446に対して経過時間比が0.9913とわずかに短くなった一方、ノード数減少のために見かけの`nps`中央値比が0.8521へ低下した。
[tatara載せ替え時のbench速度記録](../nnue-tatara-framework-and-halfkp-vm/nnue-tatara-framework-and-halfkp-vm-bench-speed.md)でも確認されたとおり、深さ5の`bench`では局面ごとに継続履歴表を初期化する固定費が経過時間の約6割を占めるため、探索ノード数が15.5%減ると同じ経過時間でも見かけの`nps`が下がる。
そこで、探索時間あたりの実戦的な強さを確かめるため、続く400ペア固定時間対局の結果と合わせて採否を判定した。

### 400ペアSTC選別対局

持ち時間10秒に1手あたり0.1秒加算（`time=10000+100`）、`lishogi`規則コード組、シード`20,000,000`の400ペアSTC選別対局では、`C2_43`は基準`P1*`に対して−11.76 Eloとなり通過基準の+5.0 Elo超を満たさなかった。
下表に先後2局1組における候補側の合計得点（0, 0.5, 1, 1.5, 2）に基づくペンタノミアル度数を示し、有効ペア数399から漏れた1ペアは4,096手の上限打ち切りによるもので、エンジン異常や反則、時間切れはすべて0件だった。

| 対戦（候補 vs 基準） | シード | 有効 / 総ペア | ペンタノミアル度数 | Elo点推定 | 95%信頼区間 | 正規化勝率 | 経過時間 |
|---|---:|---:|---|---:|---|---:|---:|
| `C2_43` vs `P1*` | `20,000,000` | 399 / 400 | `[71, 31, 213, 22, 62]` | −11.76 | `[−32.46, +8.85]` | 48.31% | 2,668.2秒 |

勝敗の内訳を見ても、2勝0敗の組では`P1*`が71組に対して`C2_43`が62組、1勝1分の組でも`P1*`が31組に対して`C2_43`が22組といずれも基準`P1*`が優勢であり、正規化勝率は48.31%にとどまった。
固定時間のもとでの実戦強さにも改善は現れず、入力次元を半減させた`QuarterPairwise`と鏡映畳み込みは`L1`表現力の後退を補えなかったといえる。

## 結論

フェーズ2の候補`C2_43`は、400ペアSTC選別で`P1*`に対し−11.76 Eloと通過基準（点推定+5.0 Elo超）を満たさず、`nps`中央値比も0.8521で棄却基準に該当した。
設計書の選別規則に従い、フェーズ2の変更コミット`1aac191ef4ca86822d4a61349bb40a9ea21c5376`をコミット`18bda81d951cdaa93dda67351c3bfce83e09acd4`で`git revert`して作業ツリーをフェーズ1末尾`3d039ce76a59640f3c0906df717d578ef0572de1`の状態へ戻し、`P2* = P1*`（`C1d_43`、`d225fc33`）に確定した。
次段階のフェーズ3では、`P2*`の要素積と学習条件（`KL`情報量、`K_t = 1,039.58 cp`、`m = 11`）を維持したまま、盤上の駒数による4区分化を実装して同じ43巻集合で選別を行う。
