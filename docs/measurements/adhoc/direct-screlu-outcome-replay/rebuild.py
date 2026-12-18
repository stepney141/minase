"""Rebuild the two direct networks from the unfitted base and regression summary."""
from fractions import Fraction
from hashlib import sha256
import json
from pathlib import Path
import runpy
import struct
import subprocess
import sys

BASE = "5257f374be3b79a6c29591044399831e6961c2289d0db44a93f764c88318f1ed"
FITTED = "9915da2407177ae7d0d4ccff062e57a1a1077ff5ab4e3bba48695fecfaf3c877"
REFERENCE = "d7a1edb63e8acab062eb24cc52fb137a610ffc8a94243c7a75f42c89e13f5451"
HORSE = "546d2085eeadd7bf54f4e2d3dbe777cdbf6e77698ce3187377b17a2cf3f483c7"


def checked(data, expected):
    digest = sha256(data).hexdigest()
    if digest != expected:
        raise ValueError(f"expected {expected}, got {digest}")
    return data


def rebuild(summary, counts, converter, out):
    base = checked(subprocess.check_output(["git", "show",
                   "c077d554:crates/minase/nets/nnue.bin"]), BASE)
    report = json.loads(summary.read_bytes())
    if report["seed"] != 20261103 or report["selected_tau"] != 80:
        raise ValueError("unexpected fit")
    stages = json.loads(counts.read_bytes())["counts"]["nnue_now"]
    freq = [sum(stages[s]["h"][i] for s in ("0", "1")) for i in range(144)]
    if any(type(x) != int or x < 0 for x in freq) or sum(freq) != 126453:
        raise ValueError("bad horse counts")
    offsets = {}
    numerator = 0
    for state, rank, file in zip([10, 11, 20, *range(29, 47)], report["rank_coefficients"],
                                  report["file_coefficients"], strict=True):
        if len(rank) != 7 or len(file) != 6:
            raise ValueError(state)
        for i in range(144):
            r, f = divmod(i, 12)
            units = round(8 * (rank[min(r, 6)] + file[abs(2*f-11)//2]))
            offsets[state*144 + i] = units
            offsets[(state+47)*144 + 143-i] = -units
            if state == 37:
                numerator += units * freq[(11-f)*12 + r]
    mean = Fraction(numerator, sum(freq))
    print("weighted sum", numerator, "observations", sum(freq), "points", float(mean/8),
          "rounded eighths", round(mean))
    if len(offsets) != 21 * 288:
        raise ValueError("bad offsets")
    convert = runpy.run_path(str(converter))["convert"]
    for target in (REFERENCE, HORSE):
        result = bytearray(base)
        for i, units in offsets.items():
            state = i // 144
            if target == HORSE and state % 47 == 37:
                units = round(mean) * (1 if state == 37 else -1)
            pos = 192 + 4*i
            value, = struct.unpack_from("<h", base, pos)
            struct.pack_into("<h", result, pos, value+units)
        result[144:176] = sha256(result[192:]).digest()
        if target == REFERENCE:
            checked(result, FITTED)
        data = checked(convert(result), target)
        with (out / (target + ".bin")).open("xb") as stream:
            stream.write(data)
        print(target, len(data))


if __name__ == "__main__":
    rebuild(*map(Path, sys.argv[1:]))
