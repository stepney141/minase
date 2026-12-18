"""Keep each piece mean, varying the square residual in three disjoint groups."""

import json
import runpy
import struct
import sys
from hashlib import sha256
from pathlib import Path


def build(base, positions, census, out):
    src = base / "adhoc"
    original = runpy.run_path(str(src / "direct-screlu-fixed-psqt/build.py"))
    levels = runpy.run_path(str(src / "direct-screlu-square-correction/build.py"))
    convert = runpy.run_path(
        str(base / "direct-screlu-evaluation/direct-screlu-evaluation-compatibility/convert.py")
    )["convert"]
    before, weights, shift = original["delta"](positions)
    rows, stats = levels["split"](base, census, shift)
    assert {k: stats[k][0] for k in "BRH"} == {"B": 35, "R": 36, "H": 37}
    by_state = {v[0]: 1 if k in "RB" else 2 if k == "H" else 4 for k, v in stats.items()}
    masks = [by_state[i // 144 % 47] if r else 0 for i, r in enumerate(rows["pos"])]
    variants = {}
    for bits in range(8):
        body = bytearray(before)
        changes = [
            a + (r if bits & group else 0)
            for a, r, group in zip(rows["avg"], rows["pos"], masks, strict=True)
        ]
        original["symmetry"](changes)
        for i, v in enumerate(changes):
            struct.pack_into("<h", body, 192 + 4 * i, weights[2 * i] + v)
        body[144:176] = sha256(body[192:]).digest()
        actual = struct.unpack_from("<27360h", body, 192)
        assert actual[1::2] == weights[1::2]
        assert body[192 + 4 * len(shift) :] == before[192 + 4 * len(shift) :]
        assert [b - a for b, a in zip(actual[::2], weights[::2], strict=True)] == changes
        blob = convert(bytes(body))
        h = sha256(blob).hexdigest()
        variants[bits] = {"sha256": h, "from_mean": sum(bool(bits & g) for g in masks)}
        if 0 < bits < 7:
            with (out / (h + ".bin")).open("xb") as f:
                f.write(blob)
    assert len({q["sha256"] for q in variants.values()}) == 8
    assert (
        variants[0]["sha256"] == "40107904c0609a3d25bc6e28fd9134dfca81a2120a10e87c6747037755993493"
    )
    assert (
        variants[5]["sha256"] == "546d2085eeadd7bf54f4e2d3dbe777cdbf6e77698ce3187377b17a2cf3f483c7"
    )
    assert variants[7]["sha256"] == original["SOURCE"]["c"]
    return variants


if __name__ == "__main__":
    assert __debug__
    print(json.dumps(build(*map(Path, sys.argv[1:])), sort_keys=True, indent=2))
