"""minaseのONNX Runtime経由のTensorRTの推論時間を、`nn-eval`を繰り返して測る。

`nn-eval`は固定局面集の288局面を`NnBatchSize`局面ずつ推論し、推論器の呼び出しの合計時間を
「NN inference (288 positions): <秒> s」の行で書く。
この時間は、局面の符号化、ONNX Runtimeの呼び出し（入力の転送、推論、出力の受け取り）、
および依頼された手のlogitの取り出しを含む。
バッチの大きさBは288の約数とし、1回の呼び出しの時間を合計時間÷(288/B)で求める。
各Bで、TensorRTのエンジンを作る`isready`の後、`nn-eval`を--warmup回捨ててから--repeats回測る。

使い方（tools/train/zero/env.shを読み込んだbashで）:
python3 ort_bench.py --minase <target/release/minase> --net <model.onnx> --cache-dir <空のディレクトリ> \
  --batches 16 96 144 288 --warmup 3 --repeats 30 --out <JSON>
"""

import argparse
import json
from pathlib import Path
import re
import statistics
import subprocess
import tempfile

POSITIONS = 288


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    for name in ("minase", "net", "cache-dir", "out"):
        parser.add_argument(f"--{name}", type=Path, required=True)
    parser.add_argument("--batches", type=int, nargs="+", required=True)
    parser.add_argument("--warmup", type=int, required=True)
    parser.add_argument("--repeats", type=int, required=True)
    options = parser.parse_args()
    results = []
    with tempfile.TemporaryDirectory() as scratch:
        for batch in options.batches:
            if POSITIONS % batch:
                raise ValueError(f"batch must divide {POSITIONS}: {batch}")
            lines = ["usi", "setoption name RuleSet value lishogi",
                     f"setoption name NnModel value {options.net}",
                     "setoption name NnCpPerLogit value 1072.6529541015625",
                     "setoption name NnBackend value tensorrt",
                     f"setoption name NnBatchSize value {batch}",
                     f"setoption name NnCacheDir value {options.cache_dir}", "isready"]
            lines += [f"nn-eval out {scratch}/b{batch}.json"] * (options.warmup + options.repeats) + ["quit"]
            output = subprocess.run([str(options.minase), "--protocol", "usi", "--search", "mcts"],
                                    input="\n".join(lines) + "\n", capture_output=True, text=True, check=True).stdout
            seconds = [float(value) for value in
                       re.findall(r"NN inference \(288 positions\): ([0-9.]+) s", output)][options.warmup:]
            if len(seconds) != options.repeats:
                raise ValueError(f"expected {options.repeats} timings, got {len(seconds)}")
            calls = POSITIONS // batch
            per_call = [value / calls * 1000 for value in seconds]
            median = statistics.median(per_call)
            results.append({"batch": batch, "call_ms_median": median, "positions_per_second": batch / median * 1000,
                            "call_ms_p10": statistics.quantiles(per_call, n=10)[0],
                            "call_ms_p90": statistics.quantiles(per_call, n=10)[-1]})
            print(json.dumps(results[-1]), flush=True)
    options.out.write_text(json.dumps({"minase": str(options.minase), "net": str(options.net),
                                       "warmup": options.warmup, "repeats": options.repeats,
                                       "results": results}, indent=2) + "\n", encoding="utf-8")


if __name__ == "__main__":
    main()
