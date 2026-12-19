"""Reproduce the fixed horse adjustment from the two archived networks."""

import runpy
import struct
import subprocess
import sys
from hashlib import sha256
from pathlib import Path


def read_weights(commit, digest):
    ref = f"{commit}:crates/minase/nets/nnue.bin"
    data = subprocess.check_output(["git", "show", ref])
    if sha256(data).hexdigest() != digest:
        raise ValueError(f"source hash mismatch at {commit}")
    return data


def main(dest):
    before = read_weights(
        "6d47da2a9663918f8992290834d9c47e695de98f",
        "5257f374be3b79a6c29591044399831e6961c2289d0db44a93f764c88318f1ed",
    )
    corrected = read_weights(
        "5ea526496b2e1b2babf46dd14dc54a55992aa889",
        "9915da2407177ae7d0d4ccff062e57a1a1077ff5ab4e3bba48695fecfaf3c877",
    )
    # MNUE v5 stores middlegame and endgame i16 scores in pairs after the header.
    # 1159 eighths of a point is the occupancy-weighted mean rounded once.
    weights = bytearray(corrected)
    for state, delta in ((37, 1159), (37 + 47, -1159)):
        for square in range(144):
            offset = 192 + 4 * (144 * state + square)
            (base,) = struct.unpack_from("<h", before, offset)
            struct.pack_into("<h", weights, offset, base + delta)
    weights[144:176] = sha256(weights[192:]).digest()

    convert = runpy.run_path(
        "docs/measurements/direct-screlu-evaluation/"
        "direct-screlu-evaluation-compatibility/convert.py"
    )["convert"]
    data = convert(weights)
    digest = sha256(data).hexdigest()
    if digest != "546d2085eeadd7bf54f4e2d3dbe777cdbf6e77698ce3187377b17a2cf3f483c7":
        raise ValueError(f"unexpected network hash: {digest}")
    path = dest / (digest + ".bin")
    with path.open("xb") as f:
        f.write(data)
    print(path.resolve())


if __name__ == "__main__":
    main(Path(sys.argv[1]))
