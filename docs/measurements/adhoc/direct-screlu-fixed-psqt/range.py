"""Compare constant and piece-count-dependent corrections on 12,127 previously recorded positions."""

import json
import struct
import sys
from hashlib import sha256
from pathlib import Path


def mean(a):
    return sum(a) / len(a)


def dot(x, y):
    return sum(a * b for a, b in zip(x, y, strict=True))


def centered(x):
    m = mean(x)
    return [a - m for a in x]


def truncate(n, d):
    return (-1 if n < 0 else 1) * (abs(n) // d)


def main(folder, refs):
    data = (folder / "comparison.jsonl").read_bytes()
    assert (
        sha256(data).hexdigest()
        == "6d786b1d74d3c7438bf13add327391c34cb7dc4fecc32a8cb401fe2c2224f7e1"
    )
    old, new = [
        struct.unpack_from("<27360h", (folder / (key + ".bin")).read_bytes(), 192)
        for key in ("before", "corrected")
    ]
    assert old[1::2] == new[1::2]
    delta = [b - a for a, b in zip(old[::2], new[::2], strict=True)]
    assert sum(bool(d) for d in delta) == 6016 and not any(delta[13536:])
    u, c, g = [
        json.loads((refs / (name + ".json")).read_bytes())
        for name in ("base", "corrected", "gen3")
    ]
    assert u["nonlinear"] == c["nonlinear"]
    assert len(g["evaluation"]) == len(u["linear"]) == len(data.splitlines()) == 12127
    rows = []
    for k, line in enumerate(data.splitlines()):
        p = json.loads(line)
        q = p["pieces"] - 2
        assert 0 <= q <= 90
        a, b = p["indices"]
        assert sum(delta[i] for i in a) == -sum(delta[i] for i in b)
        for weights, out in ((old, u), (new, c)):
            nom = sum(weights[2 * i] * q + weights[2 * i + 1] * (90 - q) for i in a)
            assert truncate(nom, 720) == out["linear"][k]
            assert out["evaluation"][k] == out["linear"][k] + out["nonlinear"][k]
        diff = sum(delta[i] for i in a)
        d = c["evaluation"][k] - u["evaluation"][k]
        assert abs(diff * q / 720 - d) < 2
        rows.append((p["pieces"], diff / 8, d, u["evaluation"][k], g["evaluation"][k]))
    for low, high in ((2, 92), (81, 92), (61, 80), (41, 60), (2, 40)):
        subset = [r for r in rows if low <= r[0] <= high]
        n, x, y, a, b = zip(*subset, strict=True)
        print(
            json.dumps(
                dict(
                    pieces=[low, high],
                    positions=len(n),
                    mean_pieces=mean(n),
                    slope_G_U=dot(centered(a), centered(b))
                    / dot(centered(a), centered(a)),
                    slope_U_G=dot(centered(a), centered(b))
                    / dot(centered(b), centered(b)),
                    slope=dot(x, y) / dot(x, x),
                    mean_abs_effect=mean(list(map(abs, y))),
                    error={
                        str(r): mean(
                            [abs(z * r - v) for z, v in zip(x, y, strict=True)]
                        )
                        for r in (0, 0.5, 2 / 3, 1)
                    },
                )
            )
        )


if __name__ == "__main__":
    assert __debug__
    main(*map(Path, sys.argv[1:]))
