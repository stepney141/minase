"""Compare checked histories with the archived 47 cases, by game and ply."""

import json
import sys
from pathlib import Path


def collect(earlier, folder):
    known = set()
    for row in earlier.read_text().splitlines():
        name, *fields = row.split("\t")
        known.add((name, *map(int, fields)))
    assert len(known) == 47
    games = set()
    found = set()
    for name in ("prior", "jcsa", "c1", "c2", "d24", "d25", "d26", "d30"):
        directory = folder / name
        rows = {}
        for stage in ("first", "again"):
            for raw in (directory / (stage + ".jsonl")).read_bytes().splitlines():
                r = json.loads(raw)
                rows[(r["run"], r["pair"], r["game"])] = r
        assert not (games & rows.keys())
        games.update(rows)
        for key, r in rows.items():
            found.update((*key, v["hand"]) for v in r["found"])
    assert known <= found and len(found) == 52 and len(games) == 7142
    for row in sorted(found - known):
        print(*row, sep="\t")


if __name__ == "__main__":
    collect(*map(Path, sys.argv[1:]))
