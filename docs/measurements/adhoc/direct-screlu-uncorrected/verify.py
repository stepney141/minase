"""補正前の重みを変換し、当時の実行ファイルと全局面の評価を突き合わせる。"""
from hashlib import sha256
import json
from pathlib import Path
import runpy
import sys

import numpy as np


def main(work, tmp, destination):
    measurements = work / "docs/measurements"
    lineage = runpy.run_path(str(measurements / "adhoc/direct-screlu-correction-and-piece-removal/source.py"))
    checks = measurements / "direct-screlu-evaluation/direct-screlu-evaluation-compatibility"
    convert = runpy.run_path(str(checks / "convert.py"))["convert"]
    compare = runpy.run_path(str(checks / "compat.py"))
    before = lineage["payload"]("before", tmp)
    corrected = lineage["payload"]("corrected", tmp)
    a, b = map(lineage["sections"], (before, corrected))
    if [key for key in a if a[key] != b[key]] != ["linear_midgame"]:
        raise ValueError("unexpected difference")
    data = convert(before)
    digest = sha256(data).hexdigest()
    net = tmp / (digest + ".bin")
    with net.open("xb") as f:
        f.write(data)
    old = tmp / "source/target/release/minase"
    current = compare["CACHE"] / "e057548780ba86738fd1c25bcd67ab24b49b7430/minase"
    raw = (compare["DATA"] / "positions.json").read_bytes()
    if sha256(raw).hexdigest() != "a712acb3fadc5086c1e3d7aa677853188094c7037d8075a918297fba34ec8e72":
        raise ValueError("position set")
    positions = json.loads(raw)
    if len(positions) != 12127:
        raise ValueError(len(positions))
    values = compare["values"]
    initial = values(old, None, positions)
    final = values(current, net, positions)
    reference = values(current, destination / compare["LEGACY"]["corrected"][2], positions)
    for key in ("evaluation", "nonlinear"):
        if not np.array_equal(initial[key], final[key]):
            raise ValueError(key)
    if not np.array_equal(final["nonlinear"], reference["nonlinear"]):
        raise ValueError("nonlinear terms")
    print("matched", len(positions), digest, len(data))
    offset = reference["evaluation"] - final["evaluation"]
    print("correction to side to move", np.count_nonzero(offset), offset.min(), offset.max())
    with (destination / net.name).open("xb") as f:
        f.write(data)


if __name__ == "__main__":
    main(*map(Path, sys.argv[1:]))
