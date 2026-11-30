# 第1層の勾配の集約と、カーネルの変種の採否

## 目的

[NNUE学習器のGPU高速化の設計書](../../plans/archived/nnue-trainer-gpu-speedup.md)のフェーズ4として、ネットの2つの構造Simple（カーネル名の接頭辞`simple_`）とLayerStack（同じく`ls_`）のカーネルの6つの変種を、1つずつ直前の版と比べる。
変種は、`simple_sparse_reduce`の起動の仕方、`simple_virtual_reduce`、2つの構造の`head_partials`、`ls_adamw`の単精度化、および`simple_sparse_reduce`の単精度の累積である。
採否はGPUの1更新の区間ごとの時間で決め、足し算の順序や精度を変える変種は検証の損失の基準でも判定する。

## コマンドライン

各変種の速さは[variant.sh](nnue-trainer-gpu-speedup-kernel-variants/variant.sh)を`variant.sh <直前の版> <変種> <layerstack|simple> <出力ディレクトリ>`で実行して測った。
このスクリプトは、同じ機械で動くlishogiのBotの対局が終わるのを待ってBotのコンテナを止め、`bench-step --profile`（バッチ16,384、30更新、16スレッド、教師4本）を、直前の版と変種で組ごとに順序を入れ替えて3組測る。
Simpleは1エポック後のチェックポイント（[基準の測定](nnue-trainer-gpu-speedup-baseline.md)の`simple-epoch1`）から測った。
採る条件は、変種による中央値の短縮が、2つの版それぞれの3組の最大と最小の差のうち大きいほうを超えることである。

順序を保つ変種は、[equal.sh](nnue-trainer-gpu-speedup-kernel-variants/equal.sh)で、教師1本の4 superbatchを止めずに通した学習と、2 superbatchで止めて再開した学習の両方が、フェーズ2より前の変更前の版（`767e729f`）の結果とビット単位で一致するかを確かめた。
精度を変える変種は、[resume.sh](nnue-trainer-gpu-speedup-kernel-variants/resume.sh)で、同じ版の中で止めて再開した学習が止めずに通した学習と一致するかを確かめた。
さらに[seed.sh](nnue-trainer-gpu-speedup-kernel-variants/seed.sh)で、教師43本の標準レシピの長さ（2,890更新×8 superbatch）の学習を、直前の版のシード1と2、変種のシード1の3本走らせた。
版vをシードsで学んだ最後の検証の損失をL(v, s)とし、|L(変種, 1) − L(直前, 1)| ≤ |L(直前, 1) − L(直前, 2)|なら採るとした。
すべての変種で、`cargo test -p minase-trainer -- --ignored gpu_`と、`nnue check-equivalence`（バッチ129、4096、16384とシード1〜5）が通った。
各変種の差分は`<変種>.patch`として、各実行の出力は[results/](nnue-trainer-gpu-speedup-kernel-variants/results/)に置いた。

## エンジン

| 変種 | 内容 | 直前の版 | 変種の版 |
|---|---|---|---|
| S1 | `simple_sparse_reduce`を現れた行の一覧に対して起動する（順序を保つ） | `9b1bc83a` | [s1.patch](nnue-trainer-gpu-speedup-kernel-variants/s1.patch)（未コミット） |
| S2 | `simple_virtual_reduce`が当バッチで書いた実の行だけを読む（順序を保つ） | `9b1bc83a` | `b7aaa3c1` |
| H1s | `simple_head_partials`の活性値を4行で再利用する（順序を保つ） | `b7aaa3c1` | [h1s.patch](nnue-trainer-gpu-speedup-kernel-variants/h1s.patch)（未コミット） |
| H1l | `ls_head_partials`の活性値を4行で再利用する（順序を保つ） | `b7aaa3c1` | [h1l.patch](nnue-trainer-gpu-speedup-kernel-variants/h1l.patch)（未コミット） |
| A1 | `ls_adamw`を単精度の算術にする（精度を変える） | `b7aaa3c1` | `188d8356` |
| S3 | `simple_sparse_reduce`の範囲の中の和を単精度にする（精度を変える） | `b7aaa3c1` | `940e97e5` |

採らなかった変種（S1、H1s、H1l）はコミットしていない。
H1s、H1l、A1、およびS3は、いずれもS2を採った後の`b7aaa3c1`を直前の版として比べた。
A1はLayerStackだけを、S3はSimpleだけを変えるので、S3の変種の版`940e97e5`がA1を含んでも、Simpleの比べ方は変わらない。
規則セットは`lishogi`である。

## 環境

Intel Core Ultra 7 265KF（20コア20スレッド）、主記憶30 GiB、NVIDIA GeForce RTX 3060 Ti（8 GB）、NVIDIAドライバ620.73.04、CUDA 13.5。
速さの測定の間は、同じ機械のlishogiのBotのコンテナを止めた。
A1とS3の`bench-step`の一部は、別の変種のビルドとCPUで並行したが、比べたのはCUDAのイベントで測るGPUの区間の時間である。
変種の速さは2026年11月29日1時15分から3時17分に測った。

## 結果

### 速さ

次の表は`bench-step`の区間ごとの時間の中央値であり、括弧の中は3組の最大と最小の差、単位はミリ秒である。

| 変種 | 区間 | 直前の版 | 変種 | 差 | 判定 |
|---|---|---|---|---:|---|
| S1 | 逆伝播 | 23.020（0.474） | 22.555（0.487） | 0.465 | 採らない |
| S2 | 逆伝播 | 22.623（1.002） | 18.929（0.240） | 3.694 | 採る |
| H1s | 逆伝播 | 19.098（0.409） | 18.865（0.317） | 0.232 | 採らない |
| H1l | 逆伝播 | 6.027（0.018） | 5.990（0.056） | 0.037 | 採らない |
| A1 | 最適化器 | 0.877（0.017） | 0.143（0.002） | 0.734 | 採る |
| S3 | 逆伝播 | 19.059（0.275） | 14.163（0.112） | 4.896 | 採る |

GPUの1更新の計算の時間（`compute_ms`、順伝播、逆伝播、および最適化器の合計）は、Simpleが34.17ミリ秒（S2の後）から29.30ミリ秒（S3の後）に、LayerStackが11.73ミリ秒（A1の前）から10.99ミリ秒（A1の後）になった。

### 一致

S2は、教師1本の学習と再開の両方で変更前の版とビット単位で一致した。
S1、H1s、H1lも一致したが、速さの条件を満たさなかったので採らなかった。
A1とS3は、同じ版の中で止めて再開した学習が止めずに通した学習と一致した。

### 検証の損失（標準レシピの長さ、最後のsuperbatchの検証損失）

| 変種 | L(直前, 1) | L(直前, 2) | L(変種, 1) | 変種による差 | シードによる差 | 判定 |
|---|---:|---:|---:|---:|---:|---|
| A1（LayerStack） | 0.000940829 | 0.000933966 | 0.000942366 | 1.54×10⁻⁶ | 6.86×10⁻⁶ | 採る |
| S3（Simple） | 0.001064678 | 0.001075057 | 0.001061500 | 3.18×10⁻⁶ | 1.04×10⁻⁵ | 採る |

S3の判定の学習では、Simpleの学習は直前の版で毎秒約47万局面、S3の版で毎秒約55万局面だった。

## 結論

S2、A1、およびS3を採り、S1、H1s、およびH1lは中央値の短縮が版ごとの最大と最小の差を超えなかったので採らなかった。
`simple_sparse_reduce`の時間を決めていたのは、起動の仕方ではなく範囲の中の倍精度の加算だった。
