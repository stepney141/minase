"""Score the same four paths with the same four evaluators at even horizons."""

import json
import runpy
import sys
from hashlib import sha256
from pathlib import Path


def branch(folder, i, case, arm):
    paths = []
    for suffix in ("cg", "cc"):
        label = arm + suffix
        r = json.loads((folder / f"{i:04d}-{label}.json").read_bytes())
        assert r["nodes"] == 20000 and r["key"] == case["key"] and r["label"] == label
        path = r["moves"][:60]
        assert r["stop"] == len(case["moves"]) + len(path)
        assert (r["source"] == "terminal") == (len(r["moves"]) <= 60)
        paths.append((path, r["status"] if r["source"] == "terminal" else "ongoing"))
    assert paths[0] == paths[1]
    return paths[0]


def observations(ec, plan, cases, api, engine, cfg, state, legacy):
    (rules,) = {r["rules"] for r in cases}
    with engine(api, cfg["g"], rules) as probe:
        for i, case in enumerate(cases):
            assert case["key"][1] == case["cluster"][1]
            start = case["moves"]
            assert len(start) == 60 + case["side"]
            for arm in plan["first"]:
                path, expected = branch(ec / "fixed", i, case, arm)
                moves = start + path
                _, status, board = state(legacy, api, probe, moves, rules)
                assert status == expected
                for t in plan["times"]:
                    ended = status != "ongoing" and len(path) <= t
                    point = start + path[:t]
                    assert ended or len(point) == len(start) + t
                    assert ended or len(point) % 2 == case["side"]
                    yield dict(
                        key=case["key"],
                        cluster=case["cluster"],
                        i=i,
                        arm=arm,
                        time=t,
                        side=case["side"],
                        rules=rules,
                        moves=point,
                        status=status if ended else "ongoing",
                        final_board=board if ended or t == 60 else None,
                    )


def main(d, ec, early, lead, study, previous, trade, tools, usi, legacy):
    plan = json.loads((d / "questions.json").read_bytes())
    game = runpy.run_path(str(ec / "play.py"))
    design, _, cfg, _, cases = game["inputs"](ec, early, lead, study, previous)
    assert (
        sha256((ec / "design.json").read_bytes()).hexdigest() == plan["previous_design"]
    )
    assert set(plan["first"]) == set(design["fixed"]["cc"])
    api = runpy.run_path(str(usi))
    player = runpy.run_path(str(trade / "choose.py"))["engine"]
    state = runpy.run_path(str(early / "window.py"))["state"]
    evaluate = runpy.run_path(str(ec.parent / "static-adjustment/measure.py"))[
        "evaluate"
    ]
    points = list(
        observations(
            ec, plan, cases, api, player, cfg, state, runpy.run_path(str(legacy))
        )
    )
    (rules,) = {r["rules"] for r in points}
    for name in plan["first"]:
        with player(api, cfg[name], rules) as evaluator:
            for row in points:
                if row["status"] != "ongoing":
                    continue
                text, value = evaluate(api, evaluator, row, name)
                board = text.split(" board ")[1].split()[0]
                if row["final_board"] is not None:
                    assert row["final_board"] == board
                assert board == row.setdefault("board", board)
                row.setdefault("values", {})[name] = value["evaluation"]
                row.setdefault("components", {})[name] = value
    for r in points:
        r["move_sha256"] = sha256(" ".join(r.pop("moves")).encode()).hexdigest()
        final = r.pop("final_board")
        if r["status"] != "ongoing":
            assert final and "values" not in r
            r["board"] = final
        print(json.dumps(r, separators=(",", ":")))


if __name__ == "__main__":
    assert __debug__
    main(*map(Path, sys.argv[1:]))
