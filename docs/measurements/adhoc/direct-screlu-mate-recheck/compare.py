"""Match equal-budget results and count newly verified mates by turn."""

from collections import Counter
import json
from pathlib import Path
import runpy
import sys


def keys(games):
    return {k + (p["hand"],) for k, row in games.items() for p in row["found"]}


def tally(games):
    stats = Counter()
    for row in games.values():
        stats.update(
            games=1,
            turns=row["tested"],
            mate=len(row["found"]),
            nomate=row["no_mate"],
            open=sum(row["unknown"].values()),
            games_with_mate=bool(row["found"]),
            visits=row["visits"],
        )
    assert stats["turns"] == stats["mate"] + stats["nomate"] + stats["open"]
    return dict(stats)


def verify(games, path):
    rows = [json.loads(s) for s in path.read_bytes().splitlines()]
    proofs = {(r["run"], r["pair"], r["game"], r["hand"]): r for r in rows}
    assert len(proofs) == len(rows) and keys(games) == set(proofs)
    for k, row in games.items():
        assert Counter(d for _, d in row["open"]) == row["unknown"]
        hands = {i for i, _ in row["open"]}
        assert len(hands) == len(row["open"])
        for point in row["found"]:
            n = point["hand"]
            assert n not in hands
            proof = proofs[k + (n,)]
            assert (point["line"], point["visits"]) == (
                proof["proved"]["line"],
                proof["proved"]["visits"],
            )
            assert (
                point["side"] == proof["actor"] and point["actual"] == proof["actual"]
            )


def main(base, previous, folder):
    load = runpy.run_path(str(base / "direct-screlu-move-limit/compare.py"))["load"]
    old = load(previous)
    first = load(folder / "first.jsonl")
    again = load(folder / "again.jsonl")
    assert old.keys() == first.keys()
    for k in first:
        assert all(
            old[k][field] == first[k][field]
            for field in ("candidate", "turns", "tested", "result")
        )
    verify(first, folder / "first-verified.jsonl")
    verify(again, folder / "again-verified.jsonl")
    revised = first | again
    for k, n in ((t[:3], t[3]) for t in keys(old) - keys(revised)):
        assert n in {h for h, _ in revised[k]["open"]}
    print(
        json.dumps(
            dict(
                original=tally(old),
                current=tally(first),
                extended=tally(revised),
                equal_new=sorted(keys(first) - keys(old)),
                equal_missing=sorted(keys(old) - keys(first)),
                extra=sorted(keys(revised) - keys(old)),
                missing=sorted(keys(old) - keys(revised)),
            )
        )
    )


if __name__ == "__main__":
    main(*map(Path, sys.argv[1:]))
