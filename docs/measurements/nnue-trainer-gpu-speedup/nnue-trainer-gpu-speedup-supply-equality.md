# 順序を保つ並列の供給の、変更前との一致の確認

## 目的

[NNUE学習器のGPU高速化の設計書](../../plans/nnue-trainer-gpu-speedup.md)のフェーズ2で、学習と検証のバッチを常駐のワーカーで並列に組む版（変更後）が、変更前の版と同じ引数の学習で、重み、2つのモーメント、更新番号、訓練損失、および検証の損失と統計をビット単位で同じにするかを確かめる。

## コマンドライン

[run.sh](nnue-trainer-gpu-speedup-supply-equality/run.sh)を`run.sh <変更後のバイナリ> <出力ディレクトリ>`で実行した。
各学習の共通の引数は次のとおりである。

```text
minase-trainer nnue train <layerstack|simple> --data data/nnue-generation-iteration/gen-1/teacher/book-0.mnsd \
  --rules lishogi --teacher-cp-per-logit 733.1159421542734 --lambda 1.0 --batch 16384 \
  --validation-superbatches 1 --seed 1 --device cuda --threads <16|3> \
  --batches-per-superbatch <50|10> --superbatches <4|14> --lr-schedule <cosine:4:0.027|cosine:14:0.027>
```

一時ファイルの経路では`--buckets 2 --bucket-positions 1300000 --scratch-dir <出力ディレクトリ>/scratch`を加えた。
再開は、同じ引数で`--superbatches 2`まで学んでから、`--superbatches 4 --resume <同じディレクトリ>`で続けた。
比較には[compare.py](nnue-trainer-gpu-speedup-supply-equality/compare.py)を使った。
`latest.npz`は、メタデータ（`meta.npy`）を除く全配列をバイト列で比べ、メタデータは経過時間の欄を除いて比べた。
`training.jsonl`は、時間、速さ、GPUメモリの欄を除いた全欄を比べた。

教師データは、世代反復の第1世代の教師のファイル1本で、訓練局面が2,216,190局面、1エポックの更新回数が135回、検証局面が117,493局面である。
`--batches-per-superbatch 50`では、3番目のsuperbatchがエポックの境界で35更新と15更新の2つの区間に分かれ、15更新の区間はワーカー数16より短い。
`--batches-per-superbatch 10`では、すべての区間がワーカー数16より短い。
検証は7個の満杯のバッチと2,805局面の端数のバッチからなる。

## エンジン

- 変更前：`master`の`767e729f`のminase-trainer。
- 変更後：ブランチ`nnue-trainer-gpu-speedup`の`7a749de7`のminase-trainer。
- どちらも`cargo build --release -p minase-trainer`でビルドした。規則セットは`lishogi`である。

## 環境

Intel Core Ultra 7 265KF（20コア20スレッド）、主記憶30 GiB、NVIDIA GeForce RTX 3060 Ti（8 GB）、NVIDIAドライバ620.73.04、CUDA 13.5。
一致の確認なので、同じ機械の他の処理は止めていない。

## 結果

| 構造 | 経路 | 比べた組 | 結果 |
|---|---|---|---|
| LayerStack | メモリ上 | 変更前16スレッドと変更後16スレッド | 一致 |
| LayerStack | メモリ上 | 変更前16スレッドと変更後3スレッド | 一致 |
| LayerStack | メモリ上 | 変更前と、変更後の2 superbatchからの再開 | 一致 |
| LayerStack | 一時ファイル | 変更前と変更後 | 一致 |
| LayerStack | 一時ファイル | 変更前と、変更後の2 superbatchからの再開 | 一致 |
| LayerStack | メモリ上 | 区間が10更新の変更前と変更後 | 一致 |
| LayerStack | 一時ファイル | 区間が10更新の変更前と変更後 | 一致 |
| Simple | メモリ上 | 変更前16スレッドと変更後16スレッド | 一致 |
| Simple | メモリ上 | 変更前16スレッドと変更後3スレッド | 一致 |
| Simple | メモリ上 | 変更前と、変更後の2 superbatchからの再開 | 一致 |
| Simple | 一時ファイル | 変更前と変更後 | 一致 |
| Simple | 一時ファイル | 変更前と、変更後の2 superbatchからの再開 | 一致 |

12組のすべてで、`latest.npz`の全配列と`training.jsonl`の比べた欄が一致した。
所要時間は全体で1,564秒だった。

## 結論

変更後の版は、調べたすべての条件で変更前の版と同じ学習の結果を出したので、フェーズ2の一致の条件を満たす。
