#!/usr/bin/env python3
"""float32入出力の旧形式のZeroNetのONNXを、現行の推論器が読む形式へ書き換える。

現行の形式（docs/adr/exchange-zero-inference-tensors-as-uint8-inputs-and-packed-fp16-policies-in-pinned-memory.md）は、
入力がuint8の[バッチ, 159, 12, 12]、方策がメタデータ`policy_labels`の昇順のラベルへ詰めたFP16、価値がfloat32である。
このスクリプトは、旧形式のグラフの先頭にuint8からfloat32への`Cast`を、方策の出力の後ろにラベルを抜き出す`Gather`と
FP16への`Cast`を足し、ラベルの表は現行形式の参照のネットのメタデータから写す。重みと計算は変えない。

使い方:
    uv run --with onnx --with onnxruntime python convert_legacy_net.py <旧形式> <参照の現行形式> <出力>
書き出した後、乱数の0/1入力で旧形式と出力を比べ、価値の差とラベルの方策の差の最大を表示する。
"""

from __future__ import annotations

import sys

import numpy as np
import onnx
import onnxruntime as ort
from onnx import TensorProto, helper, numpy_helper


def convert(legacy_path: str, reference_path: str, out_path: str) -> list[int]:
    model = onnx.load(legacy_path)
    reference = onnx.load(reference_path)
    labels_text = next(p.value for p in reference.metadata_props if p.key == "policy_labels")
    labels = [int(x) for x in labels_text.split(",")]
    graph = model.graph
    (graph_input,) = graph.input
    assert graph_input.name == "input"
    for node in graph.node:
        for i, name in enumerate(node.input):
            if name == "input":
                node.input[i] = "input_f32"
    for output in graph.output:
        if output.name == "policy":
            for node in graph.node:
                for i, name in enumerate(node.output):
                    if name == "policy":
                        node.output[i] = "policy_full"
    graph_input.type.tensor_type.elem_type = TensorProto.UINT8
    cast_in = helper.make_node("Cast", ["input"], ["input_f32"], to=TensorProto.FLOAT)
    indices = numpy_helper.from_array(np.array(labels, dtype=np.int64), name="policy_labels_index")
    graph.initializer.append(indices)
    gather = helper.make_node("Gather", ["policy_full", "policy_labels_index"], ["policy_packed"], axis=1)
    cast_out = helper.make_node("Cast", ["policy_packed"], ["policy"], to=TensorProto.FLOAT16)
    graph.node.insert(0, cast_in)
    graph.node.extend([gather, cast_out])
    for output in graph.output:
        if output.name == "policy":
            output.type.tensor_type.elem_type = TensorProto.FLOAT16
            output.type.tensor_type.shape.dim[1].dim_value = len(labels)
    del model.metadata_props[:]
    model.metadata_props.add(key="policy_labels", value=labels_text)
    onnx.checker.check_model(model)
    onnx.save(model, out_path)
    return labels


def compare(legacy_path: str, out_path: str, labels: list[int]) -> None:
    rng = np.random.default_rng(1)
    x = (rng.random((8, 159, 12, 12)) < 0.05).astype(np.uint8)
    legacy = ort.InferenceSession(legacy_path, providers=["CPUExecutionProvider"])
    converted = ort.InferenceSession(out_path, providers=["CPUExecutionProvider"])
    old_policy, old_value = legacy.run(["policy", "value"], {"input": x.astype(np.float32)})
    new_policy, new_value = converted.run(["policy", "value"], {"input": x})
    print("value max abs diff", float(np.abs(old_value - new_value).max()))
    print("policy max abs diff", float(np.abs(old_policy[:, labels] - new_policy.astype(np.float32)).max()))


def main() -> int:
    legacy_path, reference_path, out_path = sys.argv[1:4]
    labels = convert(legacy_path, reference_path, out_path)
    compare(legacy_path, out_path, labels)
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
