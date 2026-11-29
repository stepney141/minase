# LayerStackのAdamWは、ホストで丸めた単精度の定数を使い、要素ごとに単精度で計算する

## ステータス

承認済み。決定日は2026年11月29日。

## コンテキスト

A型のLayerStackの学習器のAdamWのカーネル`ls_adamw`は、約177万個のパラメータの読み書き（約50 MB、作業機のRTX 3060 Tiの帯域で約0.11ミリ秒）に対して約0.88ミリ秒かかっていた。
カーネルは、バイアス補正の定数と学習率を倍精度で受け取り、要素ごとの除算と平方根を倍精度で計算していた。
GeForceのGPUの倍精度の演算速度は単精度の1/64であり（[教訓](../lessons/no-f64-in-gpu-kernel-inner-loops.md)）、HalfKP_vmのSimpleの`simple_adamw`は、すでにホストで倍精度から単精度に丸めた定数を使い、要素ごとに単精度で計算していた。
AdamWの式そのものは[PyTorchのAdamWに合わせるADR](use-pytorch-adamw-with-bias-correction.md)が定め、精度は定めていない。
CPUの参照実装の精度をGPUに合わせてから比べることは、[教訓](../lessons/match-cpu-reference-precision-to-the-gpu-before-comparing-adamw-updates.md)に従う。
決定は[NNUE学習器のGPU高速化の設計書](../plans/nnue-trainer-gpu-speedup.md)のフェーズ4で下した。

## 決定

ホストは、更新ごとに、バイアス補正の定数`1 − β^t`と、学習率の予定による倍率を掛けた学習率を倍精度で求めて単精度へ丸め、`ls_adamw`は要素ごとの更新を単精度で計算する。
CPUの参照実装は、共通の`nn::AdamCoefficients`を使わず、`layerstack/optimizer.rs`の同じ形の単精度の算術で計算する。
単精度へ丸めた学習率かバイアス補正の定数が0か非有限になる入力は、エラーにする。

## 検討した代案

倍精度の算術を保つ案は、AdamWが1更新の約7.5%を占めたままになるので採らなかった。
共通の`nn::AdamCoefficients`を単精度に改める案は、PST（駒の位置の評価表）とFM（駒の組の相互作用の補正）の学習の計算も変えるので採らなかった。

## 結果

作業機のLayerStackの最適化器の時間は、中央値で0.877ミリ秒から0.143ミリ秒になり、GPUの1更新は11.73ミリ秒から10.99ミリ秒になった（[カーネルの変種の測定](../measurements/nnue-trainer-gpu-speedup/nnue-trainer-gpu-speedup-kernel-variants.md)）。
標準レシピの長さの学習の最後の検証損失は、変更前の版との差が1.54×10⁻⁶で、変更前の版のシード1と2の差6.86×10⁻⁶より小さかった。
これは棋力が同じであることの証明ではない。
1e-100のような、単精度で0になる学習率は受け付けなくなった。
