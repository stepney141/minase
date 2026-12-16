"""Compute first-move opportunities without using the recorded choices or results."""

from collections import Counter
from pathlib import Path
from math import log, sqrt
from statistics import mean
import json
import sys
import runpy


def read(p):
    return json.loads(p.read_bytes())


def score(g):
    end = g["termination"]
    if end["kind"] == "cutoff":
        return None
    if end["kind"] == "adjudicated_draw":
        return 0.5
    assert end["kind"] == "adjudicated_win"
    return int(g["candidate_color"] == end["winner"])


def opening(api, proc, rules, legacy, state, start, threshold):
    def query(moves):
        points, status, _ = state(legacy, api, proc, moves, rules)
        return points, status

    assert 8 <= len(start) <= 12
    api["send"](proc, "usinewgame")
    initial, status = query(start)
    assert status == "ongoing"
    api["send"](proc, "moves")
    (response,) = api["read"](proc, "moves ")
    moves = response.split()[1:]
    assert moves and len(set(moves)) == len(moves)
    side = len(start) % 2
    color = ("black", "white")[side]
    gains, wins = {}, []
    for move in moves:
        points, end = query(start + [move])
        gains[move] = (points - initial) * (1 - 2 * side)
        if end.startswith("win " + color + " "):
            wins.append(move)
    return dict(initial=initial, color=color, gains=gains, wins=wins,
                categories=[abs(initial) >= threshold, max(gains.values()) >= threshold, bool(wins)])


def summarize(pairs, tests):
    complete = [(a + b) / 2 for a, b in pairs if a is not None and b is not None]
    out = dict(pairs=len(pairs), complete=len(complete), score=None)
    if complete:
        out["score"] = mean(complete)
    if pairs:
        worst = mean((x if x is not None else 0) for pair in pairs for x in pair)
        out.update(worst=worst, lower=worst - sqrt(log(tests / 0.05) / (2 * len(pairs))))
    return out


def study(label, folder, cache, cutoff, count):
    rows = {"all": [], "kept": [], "excluded": []}
    actual = Counter()
    choices = Counter()
    wdl = Counter()
    examples = []
    for n in range(1, 201):
        pair = read(folder / "pairs" / f"{n:020d}.json")
        assert n == pair["pair_number"]
        key = pair["opening"]
        data = cache[n]
        assert data["prefix"] == key
        games = pair["games"]
        assert sorted(g["candidate_color"] for g in games) == ["black", "white"]
        values = list(map(score, games))
        assert (None in values) == (pair["category"] is None)
        if None not in values:
            wdl.update(values)
        name = "excluded" if any(data["categories"]) else "kept"
        rows[name].append(values)
        rows["all"].append(values)
        for game in games:
            t = game["turns"][0]
            m = t["response"]["usi"]
            assert t["side"] == data["color"] and m in data["gains"]
            if data["categories"][1]:
                role = "candidate" if data["color"] == game["candidate_color"] else "baseline"
                choices[role] += 1
                if data["gains"][m] >= cutoff:
                    actual[role] += 1
                else:
                    examples.append([n, role, m, data["gains"][m], max(data["gains"].values())])
    possible = sum(row["categories"][1] for row in cache.values())
    assert choices["candidate"] == choices["baseline"] == possible
    return dict(tag=label, rates={k: summarize(group, count) for k, group in rows.items()},
                wdl=[wdl[1], wdl[0.5], wdl[0]], possible=possible, skipped=examples,
                actual=[actual["candidate"], actual["baseline"]])


def main(base, nets, output):
    assert __debug__
    scope = read(Path(__file__).with_name("scope.json"))
    cutoff = scope["threshold"]
    checks = scope["cases"]
    rules = "L1,L2,P0,P3,R1,E1,E3"
    _, api, engine, cfg = runpy.run_path(
        str(base / "direct-screlu-pawn-in-front-of-lion/openings.py")
    )["setup"](base, nets)
    legacy = runpy.run_path(
        str(base.parents[1] / "audits/gen3-network-against-v2-6-0-2026-12-06/analyze.py")
    )
    state = runpy.run_path(str(base / "direct-screlu-before-lead/window.py"))["state"]
    sources, folders = {}, {}
    for tag, case in checks.items():
        seed = case["seed"]
        folder = Path("data/matches") / case["name"]
        m = read(folder / "manifest.json")
        assert m["seed"] == seed and m["mode"]["kind"] == "elo" and m["max_ply"] == 4096
        assert ",".join(m["canonical_rules"]) == rules and m["rules_source"] == "lishogi"
        assert len(list((folder / "pairs").glob("*.json"))) == 200
        sources.setdefault(seed, folder)
        folders[tag] = folder
    caches, population = {}, {}
    with engine(api, cfg["C"], "lishogi") as proc:
        for seed, folder in sources.items():
            starts = {}
            for n in range(1, 201):
                prefix = read(folder / "pairs" / f"{n:020d}.json")["opening"]
                starts[n] = dict(prefix=prefix, **opening(api, proc, rules, legacy, state,
                                                          prefix["moves"], cutoff))
            assert len({tuple(t["prefix"]["moves"]) for t in starts.values()}) == len(starts)
            caches[seed] = starts
            columns = [s["categories"] for s in starts.values()]
            population[seed] = dict(kept=sum(not any(c) for c in columns),
                                    conditions=list(map(sum, zip(*columns, strict=True))),
                                    moves=sum(len(s["gains"]) for s in starts.values()))
    with output.open("x") as f:
        json.dump(caches, f, sort_keys=True)
    results = {k: study(k, folders[k], caches[v["seed"]], cutoff, len(checks))
               for k, v in checks.items()}
    print(json.dumps(dict(groups=population, results=results), indent=2))


if __name__ == "__main__":
    main(*map(Path, sys.argv[1:]))
