"""Validate the repeated controls, then count paired changes of sign."""
import csv
from pathlib import Path
import sys


def read(path):
    rows = {}
    with Path(path).open() as f:
        for key, piece, n, *values in csv.reader(f):
            kind = (key, piece, int(n))
            if kind in rows:
                raise ValueError(kind)
            rows[kind] = list(map(int, values))
    return rows


if __name__=="__main__":
    baseline, check = map(read, sys.argv[1:])
    if check.keys() != baseline.keys():
        raise ValueError("different set of piece states")
    for k, values in check.items():
        if k[0] == "initial":
            if values[1:] != baseline[k][1:]:
                raise ValueError(k)
            if k[1] in ("all", "29", "30"):
                print(k, values)
        elif k[0] == "sample":
            count, total, inverted, largest, stm, zero, new, lost = values
            ref = check[k[:2] + (0,)]
            if (count != ref[0] or inverted != ref[2] + new - lost or
                    k[2] != 0 and values[:6] != baseline[k]):
                raise ValueError((k, values, baseline[k]))
        else:
            raise ValueError(k)
    for piece in ("29", "30", "others", "all"):
        print(piece)
        for net in range(3):
            samples = [v for (tag, state, i), v in check.items()
                       if tag == "sample" and i == net and
                       (piece == "all" or piece == state or
                        piece == "others" and state not in ("29", "30"))]
            n, total, inverted, _, stm, zero, new, lost = map(sum, zip(*samples, strict=True))
            print(net, n, total, inverted, new, lost, round(100 * inverted / n, 4),
                  round(total / n, 3), stm, zero)