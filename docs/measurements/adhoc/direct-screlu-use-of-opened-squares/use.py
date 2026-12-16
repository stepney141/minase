"""Count first moves using the square vacated by a friendly dragon horse."""

import json
import runpy
import statistics
import sys
from collections import Counter
from math import sqrt
from pathlib import Path

KEYS = ("open", "both", "use", "rook", "bishop", "capture")


def read(path):
    return json.loads(path.read_bytes())


def first_step(api, moves, side, square, ply):
    origin, target = [(int(f), api["RANKS"].index(r)) for f, r in api["SQ"].findall(moves[ply - 1])]
    norm = api["owner_square"]
    a, b = norm(side, *origin)
    x, y = norm(side, *target)
    assert (a, b) == square and (x, y) != square
    dx, dy = x - a, y - b
    assert (dx == 0 or dy == 0) if b == 3 else abs(dx) == abs(dy)
    return a + (dx > 0) - (dx < 0), b + (dy > 0) - (dy < 0)


def wing(api, moves, side, log, seen, file):
    def sq(u, v):
        return (u if file == 3 else 13 - u, v)

    home = sq(4, 3)
    horse = log[home]
    moved = horse.get("moved")
    if moved is None or moved > 100:
        return Counter()
    assert seen[home] == (moved, True)
    others = [sq(x, y) for x, y in ((3, 3), (3, 2), (2, 3), (3, 4), (2, 1), (4, 1))]
    opened = moved <= 60 and all(s not in seen or seen[s][0] > moved for s in others)
    users = {}
    for rank, label in [(3, "rook"), (2, "bishop")]:
        source = sq(3, rank)
        events = log[source]
        if "moved" not in events or events["moved"] > 100:
            continue
        at = events["moved"]
        if first_step(api, moves, side, source, at) == home:
            assert moved < at
            users[label] = events
    return Counter(
        open=opened,
        both=opened and bool(users),
        use=bool(users),
        rook="rook" in users,
        bishop="bishop" in users,
        capture=any("took" in e for e in users.values()),
    )


def records(api, files, case):
    log_events = runpy.run_path(str(files / "events.py"))["events"]
    by_square = runpy.run_path(str(files / "route.py"))["by_square"]
    start = api["parse_board"](api["START"])
    homes = [{}, {}]
    for tag, (kind, side, _) in start.items():
        if kind in "rbh":
            f, r = api["owner_square"](side, *tag)
            assert (min(f, 13 - f), r) == {"r": (3, 3), "b": (3, 2), "h": (4, 3)}[kind]
            homes[side][f, r] = tag
    folder = Path("data/matches") / case["name"]
    spec = read(folder / "manifest.json")
    assert spec["seed"] == case["seed"] and spec["rules_source"] == "lishogi"
    for j, role in enumerate(["candidate", "baseline"]):
        assert spec[role]["network_sha256"] == case["networks"][j]
        assert spec[role]["identity"]["hash"] == case["commits"][j]
    ready = read(folder / "summary.json")
    assert not ready["interrupted"] and not ready["invocation_active"]
    paths = sorted((folder / "pairs").glob("*.json"))
    n = len(paths)
    assert n >= 2 and (case["pairs"] == "to_end" or n == case["pairs"])
    for i, path in enumerate(paths, 1):
        pair = read(path)
        assert pair["pair_number"] == i
        counts = [Counter(), Counter()]
        for j, (game, c) in enumerate(zip(pair["games"], ("black", "white"), strict=True)):
            assert game["candidate_color"] == c
            moves = (pair["opening"]["moves"] + [t["response"]["usi"] for t in game["turns"]])[:160]
            events = log_events(api, start, moves)
            for side in range(2):
                log = {sq: events[tag] for sq, tag in homes[side].items()}
                seen = by_square(moves, api, side)
                for file in (3, 10):
                    counts[j ^ side].update(wing(api, moves, side, log, seen, file))
        yield pair["opening"], counts


def matched(api, files):
    extra = read(Path(__file__).with_name("matched.json"))["cases"]
    for (a, left), (b, right) in zip(
        records(api, files, extra["d48"]), records(api, files, extra["d29"]), strict=True
    ):
        assert a == b and extra["d48"]["networks"][1] == extra["d29"]["networks"][1]
        yield a, [left[0], right[0]]


def report(sample):
    diffs = {k: [] for k in KEYS}
    sums = [Counter(), Counter()]
    for _, counts in sample:
        for role, count in enumerate(counts):
            sums[role].update(count)
        for k in KEYS:
            assert 0 <= counts[0][k] <= 4 and 0 <= counts[1][k] <= 4
            diffs[k].append((counts[0][k] - counts[1][k]) / 4)
    result = {}
    for k, values in diffs.items():
        n = len(values)
        pair = [s[k] for s in sums]
        change = statistics.mean(values)
        assert change == (pair[0] - pair[1]) / (4 * n)
        width = 1.96 * statistics.stdev(values) / sqrt(n)
        result[k] = dict(sides=pair, delta=change, interval=[change - width, change + width])
    return dict(pairs=n, metrics=result)


if __name__ == "__main__":
    assert __debug__
    module, src, *labels = sys.argv[1:]
    api = runpy.run_path(module)
    plan = read(Path(__file__).with_name("plan.json"))
    assert labels and len(labels) == len(set(labels))
    out = {
        k: report(
            matched(api, Path(src)) if k == "matched" else records(api, Path(src), plan["cases"][k])
        )
        for k in labels
    }
    print(json.dumps(out, indent=2))
