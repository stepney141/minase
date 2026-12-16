"""Stop each original game at the specified time or the first lead by either side."""

import json
import runpy
import sys
from collections import Counter
from pathlib import Path

HERE = Path(__file__).parent
source = runpy.run_path(str(HERE / "games.py"))


def schedule(rows, hits, horizons):
    c_index = {tuple(r["key"][:3]): j for j, r in enumerate(hits["c15"])}
    assert len(c_index) == 169
    jobs = {"start": [], "response": [], "both": []}

    def add(game, group, tag, stop):
        assert 0 < game["opening"] <= stop < len(game["moves"]) <= 4096
        task = {
            "key": [*game["key"], tag],
            "cluster": game["cluster"],
            "side": game["side"],
            "rules": game["rules"],
            "moves": game["moves"][:stop],
        }
        jobs[group].append(task)
        return group, len(jobs[group]) - 1

    ends = Counter()
    for j, game in enumerate(rows):
        moves = game["moves"]
        side = game["side"]
        key = game["key"]
        cl = game["cluster"]

        first = game["event"]
        opp = c_index.get(tuple(key))
        branches = {}
        if first is not None:
            branches["g15"] = first
        if opp is not None:
            branches["c15"] = opp
        end = len(moves)
        edge = None
        for name, i in branches.items():
            r = hits[name][i]
            ply = len(r["moves"])
            assert (
                r["cluster"] == cl
                and r["moves"] == moves[:ply]
                and r["rules"] == game["rules"]
            )
            assert r["side"] == (side if name == "g15" else 1 - side)
            assert game["opening"] <= ply < len(moves) and ply != end
            if ply < end:
                end, edge = ply, (name, i)
        game["start"] = add(game, "start", "start", game["opening"])
        assert game["start"] == ("start", j)
        game["limit"] = edge
        if edge is None:
            ends["terminal"] += 1
        else:
            ends[edge[0]] += 1
            if edge[0] == "c15":
                game["response"] = add(game, "response", "response", end)
        for t in horizons:
            stop = t + (side - t) % 2
            assert stop % 2 == side
            game[str(t)] = edge if end <= stop else add(game, "both", str(t), stop)
    assert ends == {"g15": 280, "c15": 90, "terminal": 30}
    return jobs


def inputs(d, lead, study, previous):
    config = json.loads((d / "study.json").read_bytes())
    lib = runpy.run_path(str(lead / "replay.py"))
    hits = {}
    for group in ("c15", "g15"):
        protocol, plan, shared, old, hits[group] = lib["inputs"](
            lead, study, previous, group
        )
    games = source["games"](plan["folders"]["gc3"], hits["g15"])
    assert source["digest"](games) == config["source_sha256"]
    horizon = config["horizons"]
    assert horizon == [60, 120]
    jobs = schedule(games, hits, horizon)
    return (
        lib,
        lib["choices"](plan, shared, old, lead.parent),
        games,
        jobs,
        hits,
        protocol["nodes"],
    )


def main(d, lead, study, previous, trade, tools, replay, mode, args):
    assert __debug__
    lib, cfg, rows, jobs, _hits, nodes = inputs(d, lead, study, previous)
    if mode == "inspect":
        assert not args
        counts = {k: len(v) for k, v in jobs.items()}
        print(counts, "new games", sum(counts.values()) + counts["both"])
        for h in (60, 120):
            groups = Counter(r[str(h)][0] if r[str(h)] else "terminal" for r in rows)
            print(h, dict(groups))
    elif mode == "play":
        group, label, lo, hi = args
        assert group in jobs and (group == "both" or label == "g")
        lib["continue_play"](
            runpy.run_path(str(replay)),
            tools,
            trade,
            d / group,
            jobs[group],
            {"labels": ["g", "c"], "against": "c"},
            cfg,
            label,
            int(lo),
            int(hi),
            nodes,
        )
    else:
        raise ValueError(mode)


if __name__ == "__main__":
    main(*map(Path, sys.argv[1:8]), sys.argv[8], sys.argv[9:])
