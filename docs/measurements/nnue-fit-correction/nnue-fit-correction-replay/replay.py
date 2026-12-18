"""Prepare the four recorded inputs to minase-trainer nnue fit-correction.

Run from a checkout containing c077d554. Read the private files under ROOT/data.
This script is only for replaying this measurement, not for fitting a new network.
"""

import argparse
import json
import runpy
import struct
import subprocess
from hashlib import sha256
from pathlib import Path

HERE = Path(__file__).resolve().parent
MEASURE = Path("docs/measurements")
OLD = MEASURE / "adhoc/direct-screlu-outcome-replay"
CONVERTER = MEASURE / "direct-screlu-evaluation/direct-screlu-evaluation-compatibility/convert.py"
GENERATIONS = [
    "2c0236dd6fac64bcca3cd9e548b6760006dc2240debcc0c1c1d2e9157bf02ec9",
    "736227caec4d391a73595b47be877dccb06a570baae18e0ca0030b2c0dba0129",
    "cbbccf6f5ee7097fd890086d2cf4bca72ed969da28353cb0c4a2f4d781acc244",
]


def checked(raw, expected):
    got = sha256(raw).hexdigest()
    if got != expected:
        raise ValueError(f"expected {expected}, got {got}")
    return raw


def save(path, raw):
    with path.open("xb") as f:
        f.write(raw)
    return path


def to_current(raw):
    """Convert just the 30 known v2 books with one 7-byte entry per ply and no policies."""
    if raw[:8] != b"MNSD\x02\0\0\0":
        raise ValueError("expected MNSD v2")
    raw[4] = 3
    games, entries = struct.unpack_from("<QQ", raw, 136)
    # Keep exclusions in the two low bits and leave room for a third exclusion bit.
    table = bytes.maketrans(bytes(range(16)), bytes((n & 3) | ((n & 12) << 1) for n in range(16)))
    pos = 152
    for _ in range(games):
        (n,) = struct.unpack_from("<I", raw, pos + 10)
        start = pos + 161
        pos = start + n * 7
        if pos > len(raw):
            raise ValueError("truncated game")
        flags = raw[start + 4 : pos : 7]
        if max(flags) >= 16 or any(raw[start + 5 : pos : 7]) or any(raw[start + 6 : pos : 7]):
            raise ValueError("unrecognized entry layout")
        raw[start + 4 : pos : 7] = flags.translate(table)
        entries -= n
    if pos != len(raw) or entries != 0:
        raise ValueError("entry count mismatch")
    return raw


def direct(root, d, target):
    old = runpy.run_path(str(OLD / "rebuild.py"))
    archived = json.loads((OLD / "fit.json").read_bytes())
    if any(target[k] != v for k, v in archived.items()):
        raise ValueError("direct settings or coefficients differ from fit.json")
    if target["horse"]["mean"] != 1159 or target["outputs"] != {
        "fitted.bin": old["REFERENCE"],
        "mean-horse.bin": old["HORSE"],
    }:
        raise ValueError("direct mean or output hashes differ from archived values")
    base = subprocess.check_output(["git", "show", "c077d554:crates/minase/nets/nnue.bin"])
    checked(base, old["BASE"])
    source = runpy.run_path(str(CONVERTER))["convert"](base)
    c = json.loads((OLD / "counts.json").read_bytes())["counts"]["nnue_now"]
    horse = [a + b for a, b in zip(c["0"]["h"], c["1"]["h"], strict=True)]
    counts = save(d / "horse.json", (json.dumps(horse) + "\n").encode())
    books = []
    lines = (OLD / "teachers.sha256").read_text().splitlines()
    for i, (line, record) in enumerate(zip(lines, target["data"], strict=True)):
        digest, name = line.split()
        raw = bytearray(checked((root / name).read_bytes(), digest))
        books.append(save(d / f"book-{i:02d}.mnsd", checked(to_current(raw), record["sha256"])))
    return source, ["--horse-counts", counts], books


def to_a(old):
    """Apply the P to A rename to the exact 256-wide historical networks."""
    version, net, size = struct.unpack_from("<III", old)
    offset = 16 + size
    (old_ft,) = struct.unpack_from("<I", old, offset)
    if (version, net, size, old_ft) != (0x7AF32F21, 0xB63F62C1, 194, 0xD50C138F):
        raise ValueError("unexpected network header")
    if old[12:22] != b"Features=P":
        raise ValueError("not P")
    new = bytearray(old)
    ft = ((0x811C9DC5 ^ ord("A")) * 0x01000193 & 0xFFFFFFFF) ^ 512
    struct.pack_into("<I", new, 4, net ^ old_ft ^ ft)
    new[21] = ord("A")
    struct.pack_into("<I", new, offset, ft)
    return new


def generation(root, n, data):
    folder = root / "data/nnue-generation-iteration" / f"gen-{n}"
    old = checked((folder / "train/nnue.bin").read_bytes(), GENERATIONS[n - 1])
    books = [folder / f"teacher/book-{i}.mnsd" for i in range(43 * n)]
    for p, record in zip(books, data, strict=True):
        checked(p.read_bytes(), record["sha256"])
    return to_a(old), ["--horse-from-training"], books


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("case", choices=["direct", "gen1", "gen2", "gen3"])
    parser.add_argument("root", type=Path)
    parser.add_argument("trainer", type=Path)
    parser.add_argument("destination", type=Path)
    args = parser.parse_args()
    name = args.case
    d = args.destination
    target = json.loads((HERE / f"{name}.json").read_bytes())
    d.mkdir()
    if name == "direct":
        raw, horse, books = direct(args.root, d, target)
    else:
        raw, horse, books = generation(args.root, int(name[-1]), target["data"])
    base = save(d / "base.bin", checked(raw, target["base"]))
    out = d / "result"
    subprocess.run(
        [
            args.trainer.resolve(),
            "nnue",
            "fit-correction",
            "--base",
            base,
            "--output-dir",
            out,
            "--seed",
            "20261103",
            "--tau",
            "10",
            "20",
            "40",
            "80",
            *horse,
            "--data",
            *books,
        ],
        check=True,
    )
    got = json.loads((out / "summary.json").read_bytes())
    if got != target:
        raise ValueError(
            "summary differs: "
            + ", ".join(
                sorted(
                    k
                    for k in got.keys() | target.keys()
                    if k not in got or k not in target or got[k] != target[k]
                )
            )
        )
    for file in ("fitted.bin", "mean-horse.bin"):
        checked((out / file).read_bytes(), target["outputs"][file])
    print(name, "OK")


if __name__ == "__main__":
    main()
