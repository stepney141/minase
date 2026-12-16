"""Apply the same piece-square differences to both perspectives in the existing files."""

import json
import runpy
import struct
import sys
from fractions import Fraction
from hashlib import sha256
from pathlib import Path

COUNT = 13680
SOURCE = {
    "u": "d45c5cb256bf20f9aa9c5357154eed5296e88c820f2f96edd00423cfdb505264",
    "c": "d7a1edb63e8acab062eb24cc52fb137a610ffc8a94243c7a75f42c89e13f5451",
    "g": "415020879b9086772acb168397dfa406a1432350c151f87b635b3f271153d1a9",
    "j": "3d456c9a5cf227c9d3fcb26472e96f2994c0656fa3e7e3f6c1f588ad6514e679",
}
DOSES = {"uf": ["u", 2, 3], "gf": ["g", 1, 2], "jf": ["j", 1, 2]}


def delta(src):
    before, after = [
        (src / (name + ".bin")).read_bytes() for name in ("before", "corrected")
    ]
    assert (
        sha256(before).hexdigest()
        == "5257f374be3b79a6c29591044399831e6961c2289d0db44a93f764c88318f1ed"
    )
    assert (
        sha256(after).hexdigest()
        == "9915da2407177ae7d0d4ccff062e57a1a1077ff5ab4e3bba48695fecfaf3c877"
    )
    a, b = [struct.unpack_from("<27360h", w, 192) for w in (before, after)]
    assert a[1::2] == b[1::2] and before[192 + 4 * COUNT :] == after[192 + 4 * COUNT :]
    d = [v - u for u, v in zip(a[::2], b[::2], strict=True)]
    assert sum(bool(x) for x in d) == 6016
    symmetry(d)
    return before, a, d


def symmetry(d):
    assert len(d) == COUNT and not any(d[13536:])
    for r in range(6768):
        f = r % 12
        y = r // 12 % 12
        assert d[r] == d[r + 11 - 2 * f] == -d[r + 6768 + 12 * (11 - 2 * y)]


def direct(convert, before, weights, add):
    tensor = bytearray(before)
    for i, p in enumerate(add):
        struct.pack_into(
            "<hh", tensor, 192 + 4 * i, weights[2 * i] + p, weights[2 * i + 1] + p
        )
    tensor[144:176] = sha256(tensor[192:]).digest()
    return convert(tensor)


def psqt_section(data, divisor):
    end = 12 + int.from_bytes(data[8:12], "little")
    assert data[12:end].startswith(b"Features=A(Friend)[13680->256x2],PSQT=1,")
    assert data[12:end].endswith(f",fv_scale={divisor}".encode())
    assert struct.unpack_from("<I", data, end) == (1,)
    offset = end + 8
    for _ in range(2):
        assert data[offset : offset + 17] == b"COMPRESSED_LEB128"
        offset += 21 + struct.unpack_from("<I", data, offset + 17)[0]
    assert data[offset : offset + 4] == bytes(4)
    start = offset + 4
    end = start + 4 * COUNT
    assert end < len(data)
    return start, end, struct.unpack_from("<13680i", data, start)


def layer_stack(data, divisor, add):
    start, end, w = psqt_section(data, divisor)
    updated = tuple(a + b for a, b in zip(w, add, strict=True))
    assert max(map(abs, updated)) <= 2**22
    out = data[:start] + struct.pack("<13680i", *updated) + data[end:]
    assert psqt_section(out, divisor)[2] == updated
    return out


def build(measurements, archive, positions, out):
    convert = runpy.run_path(
        str(
            measurements
            / "direct-screlu-evaluation/direct-screlu-evaluation-compatibility/convert.py"
        )
    )["convert"]
    before, weights, d = delta(positions)
    reference = {}
    for name, digest in SOURCE.items():
        saved = (archive / (digest + ".bin")).read_bytes()
        assert sha256(saved).hexdigest() == digest
        reference[name] = saved
    assert convert(before) == reference["u"]
    assert convert((positions / "corrected.bin").read_bytes()) == reference["c"]
    meta = {}
    for label, (source, num, den) in DOSES.items():
        k = {"u": 8, "g": 11, "j": 12}[source]
        add = [round(Fraction(v * k * num, 8 * den)) for v in d]
        symmetry(add)

        def update(shift, source=source, k=k):
            if source == "u":
                return direct(convert, before, weights, shift)
            return layer_stack(reference[source], k, shift)

        assert update([0] * COUNT) == reference[source]
        file = update(add)
        digest = sha256(file).hexdigest()
        assert digest not in SOURCE.values()
        with (out / (digest + ".bin")).open("xb") as f:
            f.write(file)
        meta[label] = dict(
            source=source,
            num=num,
            den=den,
            sha256=digest,
            changed=sum(bool(x) for x in add),
            min=min(add),
            max=max(add),
        )
    print(json.dumps(meta, indent=2, sort_keys=True))


if __name__ == "__main__":
    assert __debug__
    build(*map(Path, sys.argv[1:]))
