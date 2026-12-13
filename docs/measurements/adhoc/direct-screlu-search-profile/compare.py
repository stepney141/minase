from pathlib import Path
import json
import statistics
import sys


def read(file):
    rows = [json.loads(line) for line in file.read_text().splitlines()]
    if [r["i"] for r in rows] != list(range(1, 65)):
        raise ValueError(file)
    return [(r["ply"], int(r["observed"][-2].split()[7]), r["observed"][-1].split()[1])
            for r in rows]


if __name__ == "__main__":
    root = Path(sys.argv[1])
    for name in ("2a5925b2.games", "d7a1edb6.games"):
        base = read(root / "current" / name)
        for mode in ("window", "other", "all"):
            data = read(root / mode / name)
            if [p for p, _, _ in base] != [p for p, _, _ in data]:
                raise ValueError(name)
            ratio = [b / a for (_, a, _), (_, b, _) in zip(base, data, strict=True)]
            same = sum(v == w for (_, _, v), (_, _, w) in zip(base, data, strict=True))
            delta = sum(n for _, n, _ in data) / sum(n for _, n, _ in base) - 1
            print(name, mode, f"{delta:+.3%}", f"{statistics.median(ratio) - 1:+.3%}",
                  sum(r < 1 for r in ratio), sum(r == 1 for r in ratio), 64 - same)
