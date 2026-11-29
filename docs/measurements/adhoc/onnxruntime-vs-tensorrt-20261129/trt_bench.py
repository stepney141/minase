"""ONNX Runtimeを通さず、TensorRTのPython APIだけでAlphaZero型のネットを推論する時間を測る。

minaseの推論器（ONNX RuntimeのTensorRT実行プロバイダ）と同じ条件でエンジンを作る。
FP16を有効にし、最適化プロファイルは入力`input`の最小を1、最適と最大をバッチの大きさBとする。
バッチの大きさごとに、次の2つを測る。

- gpu：入力と出力を機器のメモリに置いたまま、`execute_async_v3`だけをCUDAイベントで測る。
- copy：minaseの推論器と同じく1回ずつ同期する形で、ピン留めしたホストのuint8の入力を機器へ送り、
  推論し、方策（f16）と価値（f32）をピン留めしたホストへ戻してストリームを同期するまでを、壁時計で測る。

使い方（このディレクトリのpyproject.tomlの環境で）:
uv run python trt_bench.py --onnx <model.onnx> --batches 16 96 144 288 --warmup 50 --iters 500 --out <JSON>
"""

import argparse
import json
from pathlib import Path
import statistics
import time

import tensorrt_bindings as trt
import torch

INPUT_SHAPE = (159, 12, 12)


def build(onnx: bytes, batch: int, logger: trt.Logger) -> trt.ICudaEngine:
    builder = trt.Builder(logger)
    network = builder.create_network(0)
    parser = trt.OnnxParser(network, logger)
    if not parser.parse(onnx):
        raise RuntimeError("; ".join(str(parser.get_error(i)) for i in range(parser.num_errors)))
    config = builder.create_builder_config()
    config.set_flag(trt.BuilderFlag.FP16)
    profile = builder.create_optimization_profile()
    profile.set_shape("input", (1, *INPUT_SHAPE), (batch, *INPUT_SHAPE), (batch, *INPUT_SHAPE))
    config.add_optimization_profile(profile)
    serialized = builder.build_serialized_network(network, config)
    if serialized is None:
        raise RuntimeError("engine build failed")
    return trt.Runtime(logger).deserialize_cuda_engine(serialized)


def measure(engine: trt.ICudaEngine, batch: int, warmup: int, iters: int) -> dict:
    context = engine.create_execution_context()
    context.set_input_shape("input", (batch, *INPUT_SHAPE))
    device = torch.device("cuda")
    dtypes = {trt.DataType.UINT8: torch.uint8, trt.DataType.HALF: torch.float16, trt.DataType.FLOAT: torch.float32}
    tensors = {}
    hosts = {}
    for index in range(engine.num_io_tensors):
        name = engine.get_tensor_name(index)
        shape = tuple(context.get_tensor_shape(name))
        dtype = dtypes[engine.get_tensor_dtype(name)]
        tensors[name] = torch.zeros(shape, dtype=dtype, device=device)
        hosts[name] = torch.zeros(shape, dtype=dtype).pin_memory()
        context.set_tensor_address(name, tensors[name].data_ptr())
    generator = torch.Generator().manual_seed(1)
    hosts["input"].copy_(torch.randint(0, 2, hosts["input"].shape, generator=generator, dtype=torch.uint8))
    stream = torch.cuda.Stream()
    outputs = [name for name in tensors if name != "input"]

    def with_copies() -> None:
        with torch.cuda.stream(stream):
            tensors["input"].copy_(hosts["input"], non_blocking=True)
            context.execute_async_v3(stream.cuda_stream)
            for name in outputs:
                hosts[name].copy_(tensors[name], non_blocking=True)
        stream.synchronize()

    for _ in range(warmup):
        with_copies()
    copy_ms = []
    for _ in range(iters):
        started = time.perf_counter()
        with_copies()
        copy_ms.append((time.perf_counter() - started) * 1000)

    start, end = torch.cuda.Event(enable_timing=True), torch.cuda.Event(enable_timing=True)
    with torch.cuda.stream(stream):
        for _ in range(warmup):
            context.execute_async_v3(stream.cuda_stream)
        start.record(stream)
        for _ in range(iters):
            context.execute_async_v3(stream.cuda_stream)
        end.record(stream)
    stream.synchronize()
    gpu_ms = start.elapsed_time(end) / iters
    copy_median = statistics.median(copy_ms)
    return {"batch": batch, "gpu_ms": gpu_ms, "gpu_positions_per_second": batch / gpu_ms * 1000,
            "copy_ms_median": copy_median, "copy_positions_per_second": batch / copy_median * 1000,
            "copy_ms_p10": statistics.quantiles(copy_ms, n=10)[0],
            "copy_ms_p90": statistics.quantiles(copy_ms, n=10)[-1]}


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--onnx", type=Path, required=True)
    parser.add_argument("--batches", type=int, nargs="+", required=True)
    parser.add_argument("--warmup", type=int, required=True)
    parser.add_argument("--iters", type=int, required=True)
    parser.add_argument("--out", type=Path, required=True)
    options = parser.parse_args()
    logger = trt.Logger(trt.Logger.WARNING)
    onnx = options.onnx.read_bytes()
    results = []
    for batch in options.batches:
        engine = build(onnx, batch, logger)
        results.append(measure(engine, batch, options.warmup, options.iters))
        print(json.dumps(results[-1]), flush=True)
        del engine
    options.out.write_text(json.dumps({"tensorrt": trt.__version__, "torch": torch.__version__,
                                       "gpu": torch.cuda.get_device_name(), "onnx": str(options.onnx),
                                       "warmup": options.warmup, "iters": options.iters,
                                       "results": results}, indent=2) + "\n", encoding="utf-8")


if __name__ == "__main__":
    main()
