#!/usr/bin/env python3
"""2つの学習の出力ディレクトリが、実時間の欄を除いて一致するかを確かめる。

latest.npz は meta.npy 以外の全配列をバイト列で比べ、meta.npy は経過時間の欄を除いて比べる。
印の配列 ft_update_marks.npy は変更前の形式にないので、片方だけにある場合は比べない。
training.jsonl は時間、速さ、GPUメモリの欄を除いた全欄を比べる。
"""
import io
import json
import sys
import zipfile

import numpy as np

TIME_KEYS = {
    "training_seconds",
    "validation_seconds",
    "training_positions_per_second",
    "update_seconds",
    "gpu_memory_used_bytes",
    "gpu_memory_total_bytes",
    "elapsed_seconds",
}
OPTIONAL_MEMBERS = {"ft_update_marks.npy"}


def strip(value):
    if isinstance(value, dict):
        return {k: strip(v) for k, v in value.items() if k not in TIME_KEYS}
    if isinstance(value, list):
        return [strip(v) for v in value]
    return value


def compare_npz(a, b):
    za, zb = zipfile.ZipFile(a), zipfile.ZipFile(b)
    names_a, names_b = set(za.namelist()), set(zb.namelist())
    only = names_a ^ names_b
    if only - OPTIONAL_MEMBERS:
        return [f"members differ: {sorted(only)}"]
    if only:
        print(f"note: compared without {sorted(only)}")
    problems = []
    for name in sorted(names_a & names_b):
        if name == "meta.npy":
            ma = np.load(io.BytesIO(za.read(name)), allow_pickle=False)
            mb = np.load(io.BytesIO(zb.read(name)), allow_pickle=False)
            ja, jb = (json.loads(bytes(m).decode()) for m in (ma, mb))
            if strip(ja) != strip(jb):
                problems.append(f"{name}: {strip(ja)} != {strip(jb)}")
            continue
        with za.open(name) as fa, zb.open(name) as fb:
            while True:
                ca, cb = fa.read(1 << 24), fb.read(1 << 24)
                if ca != cb:
                    problems.append(f"{name}: bytes differ")
                    break
                if not ca:
                    break
    return problems


def compare_log(a, b):
    la = [strip(json.loads(line)) for line in open(a)]
    lb = [strip(json.loads(line)) for line in open(b)]
    if la == lb:
        return []
    return [f"training.jsonl differs:\n{la}\n{lb}"]


def main():
    a, b = sys.argv[1], sys.argv[2]
    problems = compare_npz(f"{a}/latest.npz", f"{b}/latest.npz")
    problems += compare_log(f"{a}/training.jsonl", f"{b}/training.jsonl")
    for p in problems:
        print(p)
    print("MATCH" if not problems else "MISMATCH", a, b)
    sys.exit(1 if problems else 0)


if __name__ == "__main__":
    main()
