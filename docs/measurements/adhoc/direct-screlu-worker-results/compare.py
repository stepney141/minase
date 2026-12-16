"""Compare the returned move with the main worker and unique plurality choices."""
from collections import Counter
import json
from pathlib import Path
import runpy
import sys


def main(measurements, children):
    report = runpy.run_path(Path(__file__).with_name("report.py"))
    raw = report["load"](measurements)
    nets = sorted({r["network"] for r in raw})
    values = {}
    for line in Path(children).read_text().splitlines():
        row = json.loads(line)
        key = (row["net"], row["nodes"], tuple(row["coords"]), row["move"])
        if key in values:
            raise ValueError(key)
        values[key] = row["value"]

    compared = set()
    for source in nets:
        for alternative in ("main", "leader"):
            seen = set()
            for row in raw:
                if row["network"] != source:
                    continue
                team = row["team"]
                a = row["move"]
                b = (team[0]["move"] if alternative == "main" else report["most_common"](team))
                if b is None or b == a:
                    continue
                coords = tuple(row["coords"])
                seen.add((coords, a, b))
                compared.update([(coords, a), (coords, b)])
            for net in nets:
                for n in (1_600_000, 6_400_000):
                    delta = [values[net, n, c, a] - values[net, n, c, b] for c, a, b in seen]
                    counts = Counter((v > 0) - (v < 0) for v in delta)
                    print(source[:8], alternative, net[:8], n, len(seen), counts[1],
                          counts[0], counts[-1])
    if len(values) != 2 * len(nets) * len(compared):
        raise ValueError("unexpected children")
    print("moves", len(compared), "positions", len({c for c, _ in compared}))


if __name__ == "__main__":
    main(*sys.argv[1:])
