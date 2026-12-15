"""Inspect contributions to the linear midgame term at full phase, in centipawns."""

import json
import runpy
import sys
from pathlib import Path

folder = Path(sys.argv[1])
actual = Path(sys.argv[2])
base = runpy.run_path(str(folder / "direct-screlu-correction-by-piece/static.py"))["BASE"]
section = runpy.run_path(str(folder / "direct-screlu-correction-and-piece-removal/source.py"))[
    "sections"
]
a, b = (
    section((actual / (n + ".bin")).read_bytes())["linear_midgame"] for n in ("before", "corrected")
)


def delta(k, f, r):
    i = base[k] * 144 + (r - 1) * 12 + 12 - f
    assert (
        b[i] - a[i]
        == a[(base[k] + 47) * 144 + (12 - r) * 12 + 12 - f]
        - b[(base[k] + 47) * 144 + (12 - r) * 12 + 12 - f]
    )
    return (b[i] - a[i]) / 8


pieces = {}
for k, f, r in (
    ("R", 3, 3),
    ("B", 3, 2),
    ("V", 2, 3),
    ("H", 4, 3),
    ("P", 3, 4),
    ("P", 2, 4),
    ("P", 4, 4),
    ("P", 1, 4),
    ("F", 2, 1),
    ("S", 4, 1),
    ("D", 5, 3),
    ("O", 7, 2),
    ("E", 6, 1),
    ("G", 5, 1),
    ("T", 5, 2),
):
    values = [
        [f - i, r + j, delta(k, f - i, r + j) - delta(k, f, r)]
        for i in range(-1, 2)
        for j in range(-1, 3)
        if 1 <= f - i <= 12 and 1 <= r + j <= 12 and (i, j) != (0, 0)
    ]
    squares = [delta(k, y, x) for y in range(1, 13) for x in range(1, 13)]
    entry = dict(
        square=[f, r],
        value=delta(k, f, r),
        min=min(squares),
        max=max(squares),
        mean=sum(squares) / 144,
        moves=values,
    )
    pieces[k + str(f)] = entry
print(json.dumps(pieces))
