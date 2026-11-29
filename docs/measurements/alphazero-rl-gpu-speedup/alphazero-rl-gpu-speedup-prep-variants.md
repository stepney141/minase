# 学習器の前処理における2つの試作と現行方式の学習時間の比較

## 目的

[自己対局と学習器のGPU実行の高速化の設計書](../../plans/archived/alphazero-rl-gpu-speedup.md)のフェーズ4として、学習器の入力の組み立てを改める2つの試作と現行の学習器を、同じ更新列の学習で交互に測り、学習の時間の短縮が現行の5%を超える方式があるかを判定する。

## コマンドライン

測定日は2026年11月28日である。
起動スクリプト[launch-prep.py](alphazero-rl-gpu-speedup-prep-variants/launch-prep.py)で機械を借り、3つの学習器を3巡ずつ動かした。
`<A>`はNASの`/mnt/synology_nas/minase/alphazero`である。

```console
python3 launch-prep.py --offer 62976710 --label minase-gpu-speedup-prep --hours 3 --root <A> \
  --salvage-dir <A>/salvage --baseline baseline=661e3a2be21538bf11a45cda22a353d05c7d6c50 \
  --variant prefetch=7a367690de25f953db2fb9af0981f5736e72a463 \
  --variant gpu-control=777d1894ef9caccee368a1fa299fe88f779e1a0f \
  --checkpoint gpu-speedup-before/cycle-0106/train/checkpoint.pt \
  --data-list gpu-speedup-before/cycle-0106/train-data.json --latest-count 20
```

各学習は、学習器の`train`を、3回目の強化学習の条件（全体のバッチ256、ミクロバッチ64、bf16、コンパイルあり、GPU 4枚）で、学習率0.01、シード20261128、`--samples 51200`（200回の更新）、`--checkpoint-steps 50`で動かした。
初期の重みは[変更前の実行器の測定](alphazero-rl-gpu-speedup-before.md)の系列`gpu-speedup-before`のサイクル106のチェックポイント、リプレイバッファは同じサイクルの学習の392ファイル（サイクル86〜106、39,042局）であり、[前処理の上限の測定](alphazero-rl-gpu-speedup-trainer-prep.md)と同じである。
3巡の順序は、1巡目が現行、先読み、利きのGPU計算、2巡目が先読み、利きのGPU計算、現行、3巡目が利きのGPU計算、現行、先読みである。
学習の時間は、50回の更新の区間ごとに学習器がログへ書く速さから、コンパイルを含む最初の区間を除いた51〜200回目の計150回の更新の所要時間を求めたものであり、[prep_stats.py](alphazero-rl-gpu-speedup-prep-variants/prep_stats.py)で集計して[prep-stats.json](alphazero-rl-gpu-speedup-prep-variants/prep-stats.json)に置いた。

## エンジン

比べた学習器は次の3つである。どれも同じコミット`661e3a2b`から分けた。
2つの試作は採らないのでブランチを残さず、差分を[prefetch.patch](alphazero-rl-gpu-speedup-prep-variants/prefetch.patch)と[gpu-control.patch](alphazero-rl-gpu-speedup-prep-variants/gpu-control.patch)に保存した。

| 名前 | コミット | 内容 |
|---|---|---|
| 現行 | `661e3a2b` | 盤をCPUへ戻し、Rust拡張で利きの64面を計算してGPUへ送り直す |
| 先読み | `7a367690` | 1本のスレッドが次の2更新分の盤、教師、および利きの面をCPUで組み立ててピン留めメモリに置き、転送専用のCUDAストリームで送る（変更は約150行） |
| 利きのGPU計算 | `777d1894` | 利きの64面を、Rust拡張を呼ばずにPyTorchのテンソル演算で学習と同じGPUの上で計算する（新しいモジュール167行。駒の動きの表をRustとは別に持つ） |

作業機のGPU 1枚で20回の更新を行う学習を3つの学習器で行うと、書き出したネットのSHA-256と、更新に使った局面の順序のハッシュはすべて一致した。
利きのGPU計算は、固定局面集の288局面、自己対局の4,433局面、および乱数で指し進めた4,000以上の局面で、Rust拡張の出力と全要素が一致することを試験で確かめた。

## 環境

vast.aiのインスタンス63033588（出品62976710）を使い、ほかの処理を止めて実行した。所在地は米国ワシントン州で、RTX 4090を4枚とAMD EPYC 7742を積み、論理CPUは128個、出品の`pcie_bw`は25.0 GB/s、料金は1時間2.054米ドルだった。学習器のリプレイバッファを読むスレッド（`--replay-threads`）は各プロセス32本とした。

## 結果

150回の更新の時間（秒）は次のとおりである。

| 学習器 | 1回目 | 2回目 | 3回目 | 中央値 | 現行に対する短縮 |
|---|---:|---:|---:|---:|---:|
| 現行 | 14.392 | 14.410 | 14.422 | 14.410 | — |
| 先読み | 14.135 | 14.210 | 14.171 | 14.171 | 1.65% |
| 利きのGPU計算 | 14.095 | 14.177 | 14.166 | 14.166 | 1.69% |

9回の学習が書き出したネットのSHA-256は、すべて同じだった。
機械の料金は、最初の起動スクリプトの誤りで学習を始められずに削除した0.16時間を含めて、約1.12米ドルだった。

## 結論

どちらの試作も、学習の時間の短縮は現行の5%を超えなかった（先読み1.65%、利きのGPU計算1.69%）ので、設計書の基準により前処理を改めず、2つの試作は採らない。
