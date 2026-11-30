# SimpleのAdamWの省略と勾配の部分的な消去の、変更前との一致の確認

## 目的

[NNUE学習器のGPU高速化の設計書](../../plans/archived/nnue-trainer-gpu-speedup.md)のフェーズ3で、Simpleの第1層のうち印のない行のAdamWを省き、前の更新で書いた行だけの勾配を消す版（変更後）が、変更前の版と同じ学習の結果を出すか、および印を持たない変更前のチェックポイントと印を持つチェックポイントのどちらからの再開でも止めずに通した学習と同じ結果になるかを確かめる。

## コマンドライン

[run.sh](nnue-trainer-gpu-speedup-row-skip-equality/run.sh)を`run.sh <変更後のバイナリ> <出力ディレクトリ>`で実行した。
各学習の共通の引数は次のとおりである。

```text
minase-trainer nnue train simple --data data/nnue-generation-iteration/gen-1/teacher/book-0.mnsd \
  --rules lishogi --teacher-cp-per-logit 733.1159421542734 --lambda 1.0 --batch 16384 \
  --validation-superbatches 1 --seed 1 --device cuda --threads 16 \
  --batches-per-superbatch 50 --lr-schedule cosine:4:0.027 --superbatches 4
```

第1層の重み減衰が0より大きいときは省略しないことの確認では`--weight-decay-ft 0.01`を加え、教師データをメモリに収めず一時ファイルで並べ替えて読む経路では`--buckets 2 --bucket-positions 1300000 --scratch-dir <出力ディレクトリ>/scratch`を加えた。
再開は、`--superbatches 2`まで学んだ出力ディレクトリに対して、`--superbatches 4 --resume <同じディレクトリ>`で続けた。
印を持たないチェックポイントからの再開では、最初の2 superbatchを変更前の版で学び、続きを変更後の版で学んだ。
印を持つチェックポイントからの再開では、最初の2 superbatchも続きも変更後の版で学んだ。
比較には[順序を保つ並列の供給の確認](nnue-trainer-gpu-speedup-supply-equality.md)と同じ[compare.py](nnue-trainer-gpu-speedup-supply-equality/compare.py)を使った。
変更前の版のチェックポイントは、第1層の行ごとの「更新を要する」という印の配列`ft_update_marks`を持たないので、変更前と変更後を比べるときはこの配列を除き、重みと2つのモーメントを含む残りの全配列をバイト列で比べた。

## エンジン

- 変更前：`master`の`767e729f`のminase-trainer。
- 変更後：ブランチ`nnue-trainer-gpu-speedup`の`9b1bc83a`のminase-trainer。フェーズ2の並列の供給も含む。
- 規則セットは`lishogi`である。

## 環境

Intel Core Ultra 7 265KF（20コア20スレッド）、主記憶30 GiB、NVIDIA GeForce RTX 3060 Ti（8 GB）、NVIDIAドライバ620.73.04、CUDA 13.5。
出力の一致の確認であり速さは比べないので、同じ機械の他の処理は止めていない。

## 結果

| 比べた組 | 結果 |
|---|---|
| 変更前の止めずに通した学習と、変更後の止めずに通した学習 | 一致 |
| 変更前の止めずに通した学習と、変更前の2 superbatchのチェックポイント（印なし）から変更後で再開した学習 | 一致 |
| 変更前の止めずに通した学習と、変更後の2 superbatchのチェックポイント（印つき）から再開した学習 | 一致 |
| 変更後の止めずに通した学習と、変更後の印つきのチェックポイントから再開した学習（印の配列も比べた） | 一致 |
| 重み減衰0.01の変更前と変更後 | 一致 |
| 一時ファイルの経路の変更前と変更後 | 一致 |

6組のすべてで、`latest.npz`の比べた配列と`training.jsonl`の時間以外の欄が一致した。
所要時間は全体で1,326秒だった。

GPUの試験（`cargo test -p minase-trainer -- --ignored gpu_`）では、現れる行の集合が異なり、72組で共有する仮想の行を共有する連続した複数のバッチで更新した。
各更新の後に、当バッチに現れなかった行の勾配がすべて`+0.0`であることと、一度も現れていない行の重みとモーメントが変わらないことを確かめ、勾配と状態はCPUの参照実装と既存の許容誤差で一致した。
GPUとCPUの参照実装の一致を確かめる`nnue check-equivalence`は、2つの構造（LayerStackとSimple）、3つのバッチ（129、4096、16384）、および5つのシード（1〜5）の30通りがすべて通った。

## 結論

変更後の版は、調べたすべての条件で変更前の版と同じ学習の結果を出し、印の有無によらず再開した学習が止めずに通した学習と一致したので、フェーズ3の一致の条件を満たす。
