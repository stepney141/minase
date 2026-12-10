# フェーズ4：全129巻の教師データを用いたC*_fullの本学習および静的評価診断

## 目的

本書の目的は、[設計書](../../plans/archived/nnue-loss-and-layerstack-revision.md)のフェーズ4として、フェーズ3までの選別で確定した最終条件`C*`を用いて全129巻の教師データから本学習ネット`C*_full`を1本だけ生成し、健全性と静的評価の性質を現行基準`Gen3`と比べることである。
[フェーズ1選別記録](nnue-loss-and-layerstack-revision-phase1-selection.md)および[フェーズ3選別記録](nnue-loss-and-layerstack-revision-phase3-selection.md)により、最終条件`C*`には中間層が単一区分の`Pairwise`構造のままKullback-Leibler情報量（以下`KL`）を用い、出力除数`m = 11`と連動させず独立した教師勝率尺度`K_t = 1,039.58 cp`を与える設定`C1d_43`が選別された。
単位`cp`は歩兵1枚の100分の1にあたるセンチポーンを指す。
全129巻から学ぶネット`C*_full`は`Gen3`と完全に同じ教師データ集合と更新スケジュールの上で学習するため、続く駒の配置分布のずれを測る配置の距離ΔMおよび一般化逐次確率比検定（以下`GSPRT`）の短時間・長時間対局ゲートへ進む前提として、学習の健全性と静的評価の重回帰指標の変化を先に確かめる。

## コマンドライン

全129巻の教師ファイル（`book-0.mnsd`から`book-128.mnsd`）は[第3世代の学習記録](../nnue-generation-iteration/nnue-generation-iteration-gen3-training.md)と一致する数値順で学習器へ渡した。
訓練313,327,139局面を全件メモリへ載せると約35.6 GiBを要し作業機の物理メモリ30.9 GiBを超えるため、作業機の内蔵高速記憶装置（以下`NVMe`）を一時領域に使い、`--buckets 16`の一様振り分けで実行した。
また、10,000局面標本での量子化誤差と駒除去反転率は学習完了時に`summary.json`へ自動で書き出される値を採用し、静的評価の重回帰には[フェーズ0の付随スクリプト](nnue-loss-and-layerstack-revision-phase0-jcsa30/static_regression.py)を、動作検査には将棋エンジン通信手順（`USI`）経由の`bench depth 5`を実行した。
実行したコマンドは次のとおりである（静的評価の重回帰は`--eval-file`を差し替えて`Gen3`でも実行し、あわせて動作検査を実施した）。

```console
# 全129巻の本学習 C*_full
mkdir -p data/nnue-loss-and-layerstack-revision/scratch
systemd-run --user --scope -p MemoryMax=20G -p MemorySwapMax=0 nice -n 19 \
  data/worktrees/nnue-loss-and-layerstack-revision/target/release/minase-trainer nnue train layerstack \
  --data data/nnue-generation-iteration/gen-3/teacher/book-0.mnsd ... data/nnue-generation-iteration/gen-3/teacher/book-128.mnsd \
  --rules lishogi --loss kl --fv-scale 11 --teacher-cp-per-logit 1039.58 \
  --buckets 16 --bucket-positions 25000000 --scratch-dir data/nnue-loss-and-layerstack-revision/scratch \
  --lambda 1.0 --batch 16384 --batches-per-superbatch 9565 --superbatches 8 \
  --lr-schedule cosine:8:0.027 --validation-superbatches 1 --seed 2026120701 \
  --device cuda --threads 16 --output-dir data/nnue-loss-and-layerstack-revision/c-star-full

# 静的評価の重回帰と動作検査（C*_fullの例。Gen3も同様に実行）
python3 data/worktrees/nnue-loss-and-layerstack-revision/docs/measurements/nnue-loss-and-layerstack-revision/nnue-loss-and-layerstack-revision-phase0-jcsa30/static_regression.py \
  --binary data/worktrees/nnue-loss-and-layerstack-revision/target/release/minase --rules lishogi \
  --eval-file /mnt/synology_nas/minase/nnue/nets/f614c7a1eca4a218fc637ca429918adf1a19b825109054166d050d71e687dea9.bin
printf 'usi\nsetoption name RuleSet value lishogi\nsetoption name EvalFile value data/nnue-loss-and-layerstack-revision/c-star-full/nnue.bin\nisready\nbench depth 5\nquit\n' | \
  data/worktrees/nnue-loss-and-layerstack-revision/target/release/minase --protocol usi
```

## エンジン

学習器と診断用のエンジンバイナリは、フェーズ3の実験用変更を戻した後のブランチ`nnue-loss-and-layerstack-revision`（コミット`766f887a2b9619e639c7653c57198cc435b99939`）から構築した。
ソースコードはフェーズ1の確定状態である`e4950668304a1971d3d21c9647903643b009876a`と同一であり、書き出したネット`C*_full`のファイル全体のSHA-256は`f614c7a1eca4a218fc637ca429918adf1a19b825109054166d050d71e687dea9`となった。
比較基準となる`Gen3`には、公開版の標準ネット`415020879b9086772acb168397dfa406a1432350c151f87b635b3f271153d1a9`と、その元になった学習記録`data/nnue-generation-iteration/gen-3/train/summary.json`を用いた。
規則セットは学習、静的回帰診断、および`bench depth 5`のすべてで裸玉負けを含む規則群`lishogi`（[中将棋の競技規則](../../rules/chu-shogi.md)の`L1,L2,P0,P3,R1,E1,E3`）を適用した。

## 環境

計算は作業機（Intel Core Ultra 7 265KF、物理20コア、物理メモリ30.9 GiB、NVIDIA GeForce RTX 3060 Ti 8 GiB、Linux）上で2026年12月10日に実行した。
前処理から出力した訓練313,327,139局面の局面配列順序（通し番号）のSHA-256は`d801622b680f637f2e6177b26438c3457f0a28bbb6d9fb6965f0430034062b2c`、検証16,589,226局面の同SHA-256は`6f415be28e2f0b0e622ee4730af1a60fd2b04d014dc69b718e27b8974e7734a6`であり、`Gen3`の`config.json`と完全に一致している。
一時ファイルへの振り分け前処理を含めた総経過時間は1,992.68秒（うち前処理が290.39秒）、GPU使用メモリは最大1,623,982,080バイトで約1.51 GiBであった。
学習は検証区間1回あたり9,565更新にあたる`superbatch`を全8回、累計76,520更新（`summary.json`記録の1エポック19,123更新に基づく4.0015エポック）で正常終了し、一時領域に作成した中間ファイルは終了時にすべて自動削除され、`summary.json`の`status`は健全性検査通過を示す`"candidate"`となった。
また、出力ディレクトリ`c-star-full`に書き出された`nnue.bin`をSHA-256名のファイルとしてネットワーク接続ストレージへ保管し、`bench depth 5`を実行したところ、総ノード数53,228（0.104726秒）で異常0件を確かめた。

## 結果

### 本学習C*_fullの学習曲線

`C*_full`の検証損失は初期値0.011401から最終第8回まで一度も上昇せず、0.001483へ単調に低下した。
最終検証損失と最小検証損失の比は1.0000であり、43巻選別版`C1d_43`の最終検証損失0.001608からさらに7.8%低下して、過学習の兆候なく教師を129巻へ増やしたことによる汎化改善が表れている。
下表では各`superbatch`における`KL`訓練・検証損失に加え、全16,589,226検証局面における第2全結合層の0側クリップ率、非線形成分の標準偏差、位置点数表（以下`PSQT`）の初期値からの平均移動量、および教師値との符号一致率を示す。

| `superbatch` | 累計更新数 | エポック | 訓練損失（`KL`） | 検証損失（`KL`） | 第2後段層下側クリップ率 | 非線形成分標準偏差（cp） | `PSQT`平均移動量（cp） | 符号一致率 |
|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| 0 | 0 | 0.0000 | — | 0.011401 | 40.54% | 0.10 | 0.00 | 71.04% |
| 1 | 9,565 | 0.5002 | 0.001838 | 0.001636 | 29.95% | 400.33 | 18.86 | 72.15% |
| 2 | 19,130 | 1.0004 | 0.001523 | 0.001580 | 30.35% | 399.16 | 22.24 | 72.18% |
| 3 | 28,695 | 1.5005 | 0.001460 | 0.001552 | 30.80% | 400.10 | 23.50 | 72.19% |
| 4 | 38,260 | 2.0007 | 0.001430 | 0.001527 | 30.94% | 399.73 | 24.04 | 72.19% |
| 5 | 47,825 | 2.5009 | 0.001381 | 0.001514 | 30.93% | 402.48 | 24.10 | 72.20% |
| 6 | 57,390 | 3.0011 | 0.001363 | 0.001494 | 30.98% | 404.61 | 23.84 | 72.21% |
| 7 | 66,955 | 3.5013 | 0.001325 | 0.001487 | 30.85% | 404.58 | 23.70 | 72.22% |
| 8 | 76,520 | 4.0015 | 0.001319 | 0.001483 | 30.89% | 404.45 | 23.63 | 72.22% |

### Gen3および43巻選別版C1d_43との診断比較

下表では、129巻の現行基準`Gen3`、43巻選別版`C1d_43`、および129巻本学習版`C*_full`について、10,000局面標本で測った量子化前後差の平均絶対誤差（以下`MAE`）、第2後段層の0・1両側飽和率合計、および盤上の駒を1枚除いたときに評価値の符号が逆転する駒除去反転率を比べる。
また、同じ表に[第3世代比較監査](../../audits/gen3-network-against-v2-6-0-2026-12-06.md)の固定局面集における重回帰指標として、詰み評価値を除く駒得差3,000 cp以上の4,366局面の平均評価、相手王駒の周囲3升以内にある自軍の攻め駒1枚あたりの寄与`near`、その内訳である`PSQT`成分`L`と後段非線形成分`N`、終局までの残り手数が10手減ることの寄与`10ply`、および決定係数`R^2`を並べる。
学習条件列の数値は`K_t`（cp）を表し、最終検証損失は平均二乗誤差`MSE`を採る`Gen3`と`KL`を採る他2本で定義が異なるため、同じ`KL`の組どうしだけで比較する。

| ネット | 教師規模 / 学習条件 | 最終検証損失 | 量子化`MAE`（cp） | 第2後段飽和率 | 駒除去反転率 | 平均評価（cp） | `near`（cp） | `L` / `N`（cp） | `10ply`（cp） | 決定係数 `R^2` |
|---|---|---:|---:|---:|---:|---:|---:|---|---:|---:|
| `Gen3`（`41502087`） | 129巻、`mse`, `733.12` | 0.000933 | 13.18 | 52.93% | 0.268% | +7,008.85 | +50.32 | +25.04 / +25.28 | +55.08 | 0.9331 |
| `C1d_43`（`d225fc33`） | 43巻、`kl`, `1,039.58` | 0.001608 | 9.16 | 45.77% | 0.241% | +7,019.86 | +55.48 | +16.47 / +39.02 | +65.43 | 0.9292 |
| `C*_full`（`f614c7a1`） | 129巻、`kl`, `1,039.58` | 0.001483 | 15.68 | 31.40% | 0.268% | +7,003.38 | +68.97 | +27.28 / +41.70 | +62.46 | 0.9329 |

`C*_full`は`Gen3`と比べて`near`を+50.32 cpから+68.97 cpへ大きく伸ばしており、とりわけ後段非線形成分`N`が+25.28 cpから+41.70 cpへ約65%増加し、終局接近の寄与`10ply`も+55.08 cpから+62.46 cpへ向上した。
詰み評価値を含む全4,621局面で測った値でも、`Gen3`の`near`は+51.69 cp（内訳`L = +5.76 cp`、`N = +45.93 cp`）で`10ply`が+58.49 cpであったのに対し、`C*_full`は`near`が+77.71 cp（内訳`L = +7.42 cp`、`N = +70.30 cp`）で`10ply`が+66.12 cpへ上がっている。
一方、量子化`MAE`は`C*_full`で15.68 cp（最大絶対誤差97.83 cp、符号付き平均−14.06 cp）となり、`Gen3`の13.18 cp（符号付き平均+10.62 cp）よりやや大きくなった。
あわせて第1全結合層の線形活性化飽和率は`Gen3`の66.62%から`C*_full`の74.02%へ上がったものの、第2後段層の標本飽和率は52.93%から31.40%へ大きく低下し、駒除去反転の最大誤り幅も969.0 cpから626.0 cpへ縮小した。

## 結論

フェーズ4の全129巻本学習`C*_full`（`f614c7a1eca4a218fc637ca429918adf1a19b825109054166d050d71e687dea9`）は、`Gen3`と完全に同一のデータ分割のもとで異常なく学習を完了して健全性検査（`status: "candidate"`）を通過し、基準`Gen3`と比べて優勢局面での攻め駒寄与`near`および終局接近寄与`10ply`を大幅に改善した。
次の段階では、現在の作業ブランチ先端と`C*_full`の組み合わせを、`master`と標準`Gen3`ネットの組み合わせに対して、配置の距離ΔMを測る各200ペアの対局および`GSPRT`による短時間対局の関門へ進める。
