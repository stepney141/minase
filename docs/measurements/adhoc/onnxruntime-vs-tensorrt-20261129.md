# ONNX Runtimeを通す推論とTensorRT単体の推論の時間の比較

## 目的

AlphaZero型探索のネットの推論で、minaseが使うONNX RuntimeのTensorRT実行プロバイダをやめ、TensorRTを直接使えば速くなる余地があるかを、同じネットとバッチの大きさで1回の推論の時間を比べて見積もる。

## コマンドライン

測定日は2026年11月29日である。
TensorRT単体の側は、uvで作った別の環境（[pyproject.toml](onnxruntime-vs-tensorrt-20261129/pyproject.toml)、[uv.lock](onnxruntime-vs-tensorrt-20261129/uv.lock)）で[trt_bench.py](onnxruntime-vs-tensorrt-20261129/trt_bench.py)を動かした。
minaseの側は[ort_bench.py](onnxruntime-vs-tensorrt-20261129/ort_bench.py)で`minase --protocol usi --search mcts`の`nn-eval`を繰り返した。
`<N>`はネット、`<D>`はこの記録のディレクトリである。
2つを交互に2巡行った。

```console
source tools/train/zero/env.sh
# TensorRT単体（環境のディレクトリで）
uv run python <D>/trt_bench.py --onnx <N> --batches 16 96 144 288 --warmup 50 --iters 500 --out trt-r<巡>.json
# minase（ONNX Runtime経由）
python3 <D>/ort_bench.py --minase target/release/minase --net <N> --cache-dir <空のディレクトリ> \
  --batches 16 96 144 288 --warmup 3 --repeats 30 --out ort-r<巡>.json
```

`<N>`は2回目の強化学習のサイクル100のネット`cycles-rl2-az/cycle-0100/train/model.onnx`（20ブロック256チャネル）である。

TensorRT単体の側は、minaseの推論器と同じく、FP16を有効にし、最適化プロファイルの最小を1、最適と最大をバッチの大きさBとしてエンジンを作った。
測ったのは2つの時間である。
1つは、入力と出力を機器のメモリに置いたままの推論だけの時間（CUDAイベントで500回の平均）である。
もう1つは、minaseと同じく1回ずつ同期する形で、ピン留めしたホストのuint8の入力を送り、推論し、方策（f16）と価値（f32）を戻して同期するまでの時間（壁時計で500回の中央値）である。

minaseの側は、`nn-eval`が書く288局面の推論の合計時間を、呼び出しの回数288÷Bで割って1回の時間とし、30回の中央値をとった。
この時間は、ONNX Runtimeの呼び出しに加えて、局面の入力への符号化と、依頼された手のlogitの取り出しというCPUの処理を含む。
そのため、TensorRT単体との差は、ONNX Runtimeが加える時間の上限である。

## エンジン

minaseはコミット`e55beea7`の`target/release/minase`で、ONNX Runtime 1.31.1をortのrc.15で読み込み、TensorRT 10.14.1.48の実行プロバイダを使った。
TensorRT単体の側は、`tensorrt-cu13-bindings` 10.14.1.48.post1と`tensorrt-cu13-libs` 10.14.1.48（NVIDIAのパッケージ索引から取得）、およびPyTorch 2.11.0（CUDA 13.0）でバッファを確保した。
2つの側は別々にエンジンを作るので、TensorRTが選ぶカーネルは同じとは限らない。

## 環境

作業機（NVIDIA GeForce RTX 3060 Ti 8 GB、ドライバ620.73.04、Intel Core Ultra 7 265KF 20コア）で行った。
測定の前に、`nvidia-smi --query-compute-apps`で画面の表示以外にGPUを使うプロセスがないことを確かめた。
lishogiのBotは動いており、10分ごとに数秒CPUを使う。

## 結果

2巡の平均（ミリ秒）は次のとおりである（各巡の値は[results/](onnxruntime-vs-tensorrt-20261129/results/)にある）。

| B | TensorRT単体（推論だけ） | TensorRT単体（転送と同期を含む） | minase（ONNX Runtime経由） | 差 | 差の割合 | 1局面あたりの差 |
|---:|---:|---:|---:|---:|---:|---:|
| 16 | 2.148 | 2.142 | 2.254 | 0.111 | 5.2% | 6.9 µs |
| 96 | 12.236 | 12.125 | 12.646 | 0.521 | 4.3% | 5.4 µs |
| 144 | 18.255 | 18.427 | 18.723 | 0.296 | 1.6% | 2.1 µs |
| 288 | 36.151 | 36.484 | 37.877 | 1.393 | 3.8% | 4.8 µs |

TensorRT単体では、推論だけの時間と転送と同期を含む時間の差は1%以内であり、この機械ではホストとの転送はほとんど時間を占めなかった。
minaseの1回の推論は、TensorRT単体の転送込みの時間より1.6〜5.2%長かった。
差はBに比例する傾向があり（1局面あたり2〜7 µs）、呼び出し1回あたりの一定の手間より、局面ごとのCPUの処理（符号化とlogitの取り出し）によると考えられる。
符号化とlogitの取り出しは、TensorRTを直接使っても残る処理である。

## 結論

作業機のRTX 3060 Tiでは、ONNX Runtimeを通す推論はTensorRT単体より長くても約5%であり、その差の多くはONNX Runtimeをやめても残るCPUの処理と考えられるので、ONNX Runtimeをやめて得られる高速化は数%以下と見込まれる。
推論の速いRTX 4090では1回の推論が短くなり、CPUの処理の割合は大きくなるが、それはONNX Runtimeを替えても減らない。
