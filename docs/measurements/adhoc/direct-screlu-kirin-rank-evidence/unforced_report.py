"""Replay the unrestricted games and compare the two evaluations on the same starting positions."""

import json
import runpy
import sys
from collections import Counter
from hashlib import sha256
from pathlib import Path

import numpy as np


def report(folder, turns, api_path, base, legacy, referee, mobility):
    plan = json.loads(Path(__file__).with_name("unforced.json").read_bytes())
    cfg = json.loads((folder / "search.json").read_bytes())
    data = (turns / "turns.jsonl").read_bytes()
    assert sha256(data).hexdigest() == cfg["records"]
    cases = list(map(json.loads, data.splitlines()))
    assert len(cases) == 190 and plan["opponent"] == "source"
    roots = [json.loads(s) for s in (folder / f"roots-{plan['nodes']}.jsonl").open()]
    api = runpy.run_path(str(api_path))
    tools = base / "direct-screlu-kirin-back-rank"
    observe = runpy.run_path(str(tools / "results.py"))["observations"]
    activity = runpy.run_path(str(tools / "activity.py"))
    assess = runpy.run_path(str(base / "direct-screlu-piece-mobility/mobility.py"))["observe"]
    track = runpy.run_path(str(base / "direct-screlu-capture-value/value.py"))["track"]
    value = runpy.run_path(str(legacy))["value"]
    start = api["parse_board"](api["START"])
    rows, lines, facts = [], [], []
    for i, (r, root) in enumerate(zip(cases, roots, strict=True)):
        assert r["index"] == root["index"] == i
        side = r["side"]
        (origin,) = [p for p, pc in start.items() if pc == ("o", side, False)]
        first = len(r["moves"]) + 1
        for k in ("variant", "source"):
            path = folder / "free" / f"{i:04d}-{k}.json"
            game = json.loads(path.read_bytes())
            assert game["key"] == r["key"] and game["index"] == i and game["limit"] == plan["nodes"]
            assert game["nets"][side] == cfg[k] and game["nets"][1 - side] == cfg["source"]
            move = game["moves"][0]
            assert move == root[k]["move"]
            history = r["moves"] + game["moves"]
            status = game["status"]
            assert len(history) <= 4096 and (status != "ongoing" or len(history) == 4096)
            lines.append(json.dumps(dict(moves=history, status=status, rules=cfg["rules"])))
            if status == "ongoing" or status.startswith("draw "):
                score = 0.5
            else:
                assert status.startswith(("win black ", "win white "))
                score = float(status.split()[1] == ("black", "white")[side])
            stats = observe(api, r, history)
            wait = activity["delay"](api, origin, side, history, first)
            assert stats["later_visit"] == (wait is not None)
            now = history[:160]
            prior = assess(api, now)[side]
            stopped = game["depth_zero"] if "depth_zero" in game else []
            assert all(first < t <= len(history) for t in stopped)
            rows.append((dict(moves=now, side=side, first=prior, second=None), stopped, wait))
            snapshots, _ = track(api, value, start, now, 0)
            ledgers = snapshots["160"]
            mine = ledgers[side]
            for event in ("took", "lost"):
                assert stats[event] == bool(mine["counts"].get("O." + event, 0))
            take, promote, loss = mine["ledger"]["O"]
            material = sum(b - c for a, b, c in mine["ledger"].values()) - sum(
                b - c for a, b, c in ledgers[1 - side]["ledger"].values()
            )
            facts.append(
                dict(
                    score=score,
                    cutoff=status == "ongoing",
                    retreat=move == r["original"],
                    **stats,
                    credit=take,
                    promotion=promote,
                    cost=loss,
                    material=material,
                )
            )
    runpy.run_path(str(base / "direct-screlu-vertical-exchange/paired.py"))["verify"](
        lines, referee
    )
    out = activity["summarize"](rows, mobility)
    assert out["measures"]["by_160"]["counts"] == [
        sum(t["later_visit"] for t in facts[j::2]) for j in (0, 1)
    ]
    out["plies"] = sum(len(json.loads(s)["moves"]) for s in lines)
    n = len(cases)
    w = np.random.default_rng(1).multinomial(n, [1 / n] * n, 10000)
    for name in facts[0]:
        assert name not in out["measures"]
        x = np.asarray([f[name] for f in facts], dtype=float).reshape(n, 2)
        v = x[:, 0] - x[:, 1]
        out["measures"][name] = dict(
            counts=x.sum(axis=0).tolist(),
            diff=v.mean(),
            interval=np.percentile(w @ v / n, [2.5, 97.5]).tolist(),
        )
    out["outcomes"] = [
        dict(
            Counter(
                "cut" if t["cutoff"] else ("L", "D", "W")[int(2 * t["score"])] for t in facts[j::2]
            )
        )
        for j in (0, 1)
    ]
    margin = sum(f["cutoff"] for f in facts) / (2 * n)
    out["bounds"] = [out["measures"]["score"]["diff"] + a * margin for a in (-1, 1)]
    return out


if __name__ == "__main__":
    print(json.dumps(report(*map(Path, sys.argv[1:])), allow_nan=False))
