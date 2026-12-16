"""Locate the second switch in each branch and compare both continuations."""

import json
import runpy
import sys
from collections import Counter
from pathlib import Path

import numpy as np

stats = runpy.run_path(str(Path(__file__).with_name("effects.py")))


def state(legacy, api, player, moves, rules):
    api["send"](player, "position startpos moves " + " ".join(moves), "state")
    (response,) = api["read"](player, "state ")
    head, status = response.split(" status ")
    marker = f"state rules {rules} board "
    assert head.startswith(marker)
    board, turn = head[len(marker) :].split()
    assert turn == "bw"[len(moves) % 2]
    assert status == "ongoing" or status.startswith(
        ("win black ", "win white ", "draw ")
    )
    if status != "ongoing":
        api["send"](player, "usinewgame")
    return legacy["material"](board), status, board


def edge_at(library, legacy, player, row, prefix, run):
    rules = row["rules"]
    start = len(prefix)
    assert start == 60 + row["side"]
    moves = prefix + run["moves"]
    timeout = 120 + row["side"]
    base, status, _ = state(legacy, library, player, moves[: row["opening"]], rules)
    assert status == "ongoing"
    for n in range(start, min(len(moves), timeout) + 1):
        value, status, _ = state(legacy, library, player, moves[:n], rules)
        if status != "ongoing":
            assert n == len(moves) and status == run["status"]
            return n, "terminal"
        if (value - base) * (1 - 2 * (n % 2)) >= 1500:
            assert n > start
            return n, "own" if row["side"] == n % 2 else "opponent"
        if n == timeout:
            return n, "horizon"
    raise ValueError("missed stopping point")


def identify(d, legacy, api, engine, cfg, rows, jobs, paired, nodes):
    (rules,) = {row["rules"] for row in rows}
    result = {w: [] for w in "cg"}
    with engine(api, cfg["g"], rules) as player:
        for row_id, row in enumerate(rows):
            if not row["60"] or row["60"][0] != "both":
                continue
            i = row["60"][1]
            case = jobs["both"][i]
            prefix = case["moves"]
            for w in "cg":
                game, _ = paired["load"](
                    d / "both", i, case, w, ("black", "white")[row["side"]], nodes
                )
                end, why = edge_at(api, legacy, player, row, prefix, game)
                result[w].append(
                    {
                        "key": [*case["key"], w, end],
                        "side": row["side"],
                        "rules": rules,
                        "moves": (prefix + game["moves"])[:end],
                        "reason": why,
                        "row": row_id,
                        "slot": i,
                    }
                )
    assert len(result["c"]) == len(result["g"]) == 343
    print(json.dumps(result))


def compare(d, tasks, rows, jobs, paired, referee, nodes):
    data = np.zeros((400, 2, 3))
    bounds = np.zeros_like(data)
    active = np.zeros(400, dtype=bool)
    end_at, lines, counts, total, unready = {}, [], {}, 0, 0
    for j, first in enumerate("cg"):
        attempts = tasks[first]
        assert len(attempts) == 343
        folder = d / ("from-" + first)
        assert len(list(folder.glob("*.json"))) == 686
        end_at[first] = dict(Counter(r["reason"] for r in attempts))
        counts[first] = {}
        for k, later in enumerate("cg"):
            outcomes = Counter()
            for i, r in enumerate(attempts):
                t = r["row"]
                seat = ("black", "white")[r["side"]]
                slot = r["slot"]
                case = jobs["both"][slot]
                assert (
                    list(rows[t]["60"]) == ["both", slot]
                    and r["side"] == rows[t]["side"]
                )
                assert r["key"] == [*case["key"], first, len(r["moves"])]
                old, _ = paired["load"](d / "both", slot, case, first, seat, nodes)
                assert r["moves"] == (case["moves"] + old["moves"])[: len(r["moves"])]
                data[t, j, 2], bounds[t, j, 2] = old["score"], 0.5 * old["cutoff"]
                new, record = paired["load"](folder, i, r, later, seat, nodes)
                if r["reason"] == "terminal":
                    assert not new["moves"] and new["status"] == old["status"]
                else:
                    assert new["moves"]
                active[t] = True
                total += len(new["moves"])
                unready += len(new["zero"])
                data[t, j, k], bounds[t, j, k] = new["score"], 0.5 * new["cutoff"]
                outcomes[
                    "cut"
                    if new["cutoff"]
                    else {0: "loss", 0.5: "draw", 1: "win"}[new["score"]]
                ] += 1
                lines.append(record)
                if len(lines) == 100:
                    paired["verify"](lines, referee)
                    lines.clear()
            counts[first][later] = [
                outcomes[tag] for tag in ["win", "loss", "draw", "cut"]
            ]
    if lines:
        paired["verify"](lines, referee)
    assert active.sum() == 343
    draws = np.random.default_rng(1).multinomial(200, [1 / 200] * 200, 10000)

    def change(x, u):
        result = stats["estimate"](draws, x, u)
        result["active"] = float(x[active].mean())
        return result

    results = {}
    diff = data[:, 0, :] - data[:, 1, :]
    margin = bounds[:, 0, :] + bounds[:, 1, :]
    for j, name in enumerate("cg"):
        results["then_" + name] = change(diff[:, j], margin[:, j])
        results["restart_" + name] = change(
            data[:, j, j] - data[:, j, 2], bounds[:, j, j] + bounds[:, j, 2]
        )
    results["interaction"] = change(
        diff[:, 0] - diff[:, 1], margin[:, 0] + margin[:, 1]
    )
    print(
        json.dumps(
            {
                "ended": end_at,
                "counts": counts,
                "results": results,
                "total": total,
                "zero": unready,
            },
            allow_nan=False,
        )
    )


def main(d, lead, study, previous, trade, tools, replay, legacy_path, mode, args):
    assert __debug__
    lib, cfg, rows, jobs, _, nodes = stats["switch"]["inputs"](d, lead, study, previous)
    api = runpy.run_path(str(replay))
    paired = runpy.run_path(str(trade / "paired.py"))
    if mode == "identify":
        assert not args
        engine = runpy.run_path(str(trade / "choose.py"))["engine"]
        identify(
            d,
            runpy.run_path(str(legacy_path)),
            api,
            engine,
            cfg,
            rows,
            jobs,
            paired,
            nodes,
        )
        return
    tasks = json.loads((d / "window.json").read_bytes())
    if mode == "play":
        first, last, lo, hi = args
        assert first in ("c", "g") and last in ("c", "g")
        lib["continue_play"](
            api,
            tools,
            trade,
            d / ("from-" + first),
            tasks[first],
            {"labels": ["c", "g"], "against": "c"},
            cfg,
            last,
            int(lo),
            int(hi),
            nodes,
        )
    elif mode == "measure":
        assert not args
        compare(d, tasks, rows, jobs, paired, tools / "target/release/referee", nodes)
    else:
        raise ValueError(mode)


if __name__ == "__main__":
    main(*map(Path, sys.argv[1:9]), sys.argv[9], sys.argv[10:])
