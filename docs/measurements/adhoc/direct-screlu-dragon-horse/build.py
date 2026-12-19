"""Replace the correction on unpromoted dragon horses by its occupancy-weighted mean."""

import json
import runpy
import struct
import sys
from fractions import Fraction
from hashlib import sha256
from pathlib import Path


def build(src, out, census):
    lookup = runpy.run_path(
        str(src / "adhoc/direct-screlu-correction-and-piece-removal/source.py")
    )
    state = runpy.run_path(
        str(src / "adhoc/direct-screlu-correction-by-piece/static.py")
    )["BASE"]["H"]
    assert state == 37
    convert = runpy.run_path(
        str(
            src
            / "direct-screlu-evaluation/direct-screlu-evaluation-compatibility/convert.py"
        )
    )["convert"]
    raw = [lookup["payload"](key, out) for key in ("before", "corrected")]
    pre, post = [lookup["sections"](a) for a in raw]
    assert [k for k in pre if pre[k] != post[k]] == ["linear_midgame"]
    assert (
        sha256(census.read_bytes()).hexdigest()
        == "d418851ff6ec126333e98d6defc416dc9d4330d4863fd14085fddd172e1ddd37"
    )
    tables = json.loads(census.read_bytes())["counts"]["nnue_now"]
    start = pre["linear_midgame"]
    fitted = post["linear_midgame"]
    cells = []
    for ix in range(144):
        f, r = divmod(ix, 12)
        n = sum(tables[stage]["h"][ix] for stage in ("0", "1"))
        # Occupancy uses file 1 first. The weights use USI file 12 first.
        us = state * 144 + r * 12 + (11 - f)
        them = (state + 47) * 144 + (11 - r) * 12 + (11 - f)
        d = fitted[us] - start[us]
        assert d == start[them] - fitted[them]
        assert d == fitted[us + 2 * f - 11] - start[us + 2 * f - 11]
        assert n >= 0
        cells.append((us, them, n, d))
    assert len({i for a, b, _, _ in cells for i in (a, b)}) == 288
    observations = sum(n for _, _, n, _ in cells)
    mean = Fraction(sum(n * d for _, _, n, d in cells), observations)
    adjustment = round(mean)
    changed = list(fitted)
    for a, b, _, _ in cells:
        changed[a] = start[a] + adjustment
        changed[b] = start[b] - adjustment
    data = bytearray(raw[1])
    for i, w in enumerate(changed):
        struct.pack_into("<h", data, 192 + 4 * i, w)
    data[144:176] = sha256(data[192:]).digest()
    assert lookup["sections"](data) == dict(post, linear_midgame=tuple(changed))
    reference = convert(raw[1])
    known = sha256(reference).hexdigest()
    assert known == "d7a1edb63e8acab062eb24cc52fb137a610ffc8a94243c7a75f42c89e13f5451"
    payload = convert(bytes(data))
    digest = sha256(payload).hexdigest()
    assert digest != known
    for key, body in ((known, reference), (digest, payload)):
        with (out / (key + ".bin")).open("xb") as f:
            f.write(body)
    losses = [abs(q - r) for q, r in zip(changed, fitted, strict=True)]
    result = dict(
        sha256=digest,
        reference=known,
        observations=observations,
        mean_cp=float(mean / 8),
        assigned=adjustment,
        assigned_cp=adjustment / 8,
        changed=sum(d > 0 for d in losses),
        maximum_shift=max(losses) / 8,
        minimum=min(changed),
        maximum=max(changed),
    )
    with (out / "weights.json").open("x") as f:
        json.dump(result, f, indent=2)


if __name__ == "__main__":
    build(*map(Path, sys.argv[1:]))
