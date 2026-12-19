"""Trace three MNUE files through the history, and compare their payloads before scoring."""
from hashlib import sha256
from pathlib import Path
import re
import struct
import subprocess
import sys

SOURCES = {
    "v260": (("bac8e2c9", "f0a83cff", "b8bebfb3"),
             "faa5fbe262745363caa55f7516b38bffdf183182ac9d1b9c66f2645194f3a985"),
    "before": (("dab97464", "6d47da2a"),
               "5257f374be3b79a6c29591044399831e6961c2289d0db44a93f764c88318f1ed"),
    "corrected": (("da460a24", "5ea52649"),
                  "9915da2407177ae7d0d4ccff062e57a1a1077ff5ab4e3bba48695fecfaf3c877"),
}


def show(commit, path):
    return subprocess.check_output(["git", "show", f"{commit}:crates/minase/{path}"])


def payload(name, directory):
    commits, digest = SOURCES[name]
    src = show(commits[0], "nets/nnue.bin")
    if sha256(src).hexdigest() != digest or any(
            show(c, "nets/nnue.bin") != src for c in commits[1:]):
        raise ValueError(commits)
    if sha256(src[192:]).digest() != src[144:176]:
        raise ValueError(name)
    with (directory / (name + ".bin")).open("xb") as f:
        f.write(src)
    print(name, *commits, digest)
    return src


def sections(b):
    if struct.unpack_from("<I", b, 104)[0] != 128:
        raise ValueError("width")
    pairs = struct.unpack_from("<27360h", b, 192)
    i = 192 + len(pairs) * 2
    values = struct.unpack_from("<47i", b, i)
    i += 47 * 4
    ft = memoryview(b)[i:i + 13680 * 128 * 2]
    i += len(ft)
    biases = struct.unpack_from("<128i", b, i)
    i += 128 * 4
    head = struct.unpack("<256hi", b[i:])
    return {"header_excluding_checksum": b[:144] + b[176:192],
            "linear_midgame": pairs[::2], "linear_endgame": pairs[1::2],
            "values": values, "transformer": ft, "biases": biases, "head": head}


def coefficients(commit):
    folder = "src/search/alphabeta" if commit == "bac8e2c9" else "src/search"
    lines = show(commit, f"{folder}/params.rs")
    entries = re.findall(rb"^    (\w+)\((\w+)\): (-?\d+), (-?\d+), (-?\d+);$", lines, re.M)
    if len(entries) != 104:
        raise ValueError((commit, len(entries)))
    return entries


if __name__ == "__main__":
    target = Path(sys.argv[1])
    old, before, corrected = [sections(payload(k, target)) for k in SOURCES]
    for key in old:
        a, b, c = old[key], before[key], corrected[key]
        if key == "transformer":
            a, b, c = (memoryview(x).cast("h") for x in (a, b, c))
        delta = [sum(x != y for x, y in zip(p, q, strict=True))
                 for p, q in ((a, b), (b, c), (a, c))]
        if (key == "linear_midgame") != (delta[1] > 0):
            raise ValueError(key)
        print(key, len(a), *delta)
    for commit in ("dab97464", "da460a24", "5ea52649"):
        if coefficients(commit) != coefficients("bac8e2c9"):
            raise ValueError(commit)
    print("104 declarations match")
