"""Reproduce the two DSA1 files from the exact historical blobs in this repository."""

from hashlib import sha256
from pathlib import Path
import struct
import subprocess
import sys

SOURCES = {
    "5ea526496b2e1b2babf46dd14dc54a55992aa889":
        "9915da2407177ae7d0d4ccff062e57a1a1077ff5ab4e3bba48695fecfaf3c877",
    "bac8e2c9367107d47d8cb3c71ae6757044d0ddc8":
        "faa5fbe262745363caa55f7516b38bffdf183182ac9d1b9c66f2645194f3a985",
}
ROWS = 13_680


def compressed(data):
    """Write one signed LEB128 section of i16 values from little-endian bytes."""
    stream = bytearray()
    for (value,) in struct.iter_unpack("<h", data):
        while not -64 <= value <= 63:
            stream.append((value & 127) | 128)
            value >>= 7
        stream.append(value & 127)
    return b"COMPRESSED_LEB128" + struct.pack("<I", len(stream)) + stream


def convert(source):
    # MNUE version 5, as specified by 5ea52649:crates/minase/src/eval/nnue/format.rs.
    width, cp_per_logit = struct.unpack_from("<If", source, 104)
    linear_end = 192 + 4 * ROWS
    ft_start = linear_end + 47 * 4
    bias_start = ft_start + ROWS * width * 2
    output_start = bias_start + width * 4
    if len(source) != output_start + 4 * width + 4:
        raise ValueError("unexpected source length")
    # Reject any bias that cannot be represented exactly as i16.
    biases = struct.pack(f"<{width}h", *struct.unpack_from(f"<{width}i", source, bias_start))
    # FNV-1a("A") XOR the combined first-layer width.
    ft_hash = ((0x811C9DC5 ^ ord("A")) * 0x01000193 & 0xffffffff) ^ (2 * width)
    scale = round(cp_per_logit * 65536 / (127 * 4096))
    header = struct.pack("<4sIiI", b"DSA1", width, scale, ft_hash)
    arrays = (biases, source[ft_start:bias_start], source[192:linear_end], source[output_start:-4])
    return header + b"".join(map(compressed, arrays)) + source[-4:]


def main(dest):
    dest.mkdir(parents=True, exist_ok=True)
    for commit, digest in SOURCES.items():
        blob = subprocess.check_output(["git", "show", f"{commit}:crates/minase/nets/nnue.bin"])
        if sha256(blob).hexdigest() != digest:
            raise ValueError(f"source hash mismatch at {commit}")
        data = convert(blob)
        path = dest / (sha256(data).hexdigest() + ".bin")
        with path.open("xb") as f:
            f.write(data)
        print(commit, path, len(data))


if __name__ == "__main__":
    main(Path(sys.argv[1]))
