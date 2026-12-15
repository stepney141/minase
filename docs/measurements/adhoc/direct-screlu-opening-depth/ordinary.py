"""Re-evaluate both continuations and obtain the engine's single-PV answer."""

import json
import runpy
import sys
from pathlib import Path


def recorded(case):
    name, idx, num = case["key"]
    record = json.loads(Path("data/matches", name, "pairs", f"{idx:020d}.json").read_bytes())
    start = record["opening"]["moves"]
    game = record["games"][num - 1]
    side = ["black", "white"][case["side"]]
    assert side == game["candidate_color"] and record["pair_number"] == idx
    offset = len(case["moves"]) - len(start)
    assert offset >= 0
    assert case["moves"] == start + [r["response"]["usi"] for r in game["turns"][:offset]]
    turn = game["turns"][offset]
    assert turn["side"] == side
    return turn["response"]["usi"]


def measure(root, api, cfg, moves, cap):
    with root["player"](api, cfg, False) as app:
        data = api["query"](app, moves, f"nodes {cap}")
    depth, unit, score, nodes, pv = data["depths"][-1]
    assert 0 < nodes <= cap and depth > 0 and data["best"] == pv.split()[0]
    return dict(depth=depth, unit=unit, score=int(score), nodes=nodes, move=data["best"])


def run(folder, module, low, high):
    root = runpy.run_path(str(folder / "roots.py"))
    api = runpy.run_path(module)
    cfg = root["config"](folder)
    order = root["cases"](folder)
    sample = json.loads((folder / "selected.json").read_bytes())["records"]
    design = json.loads((folder / "retest.json").read_bytes())
    out = folder / "ordinary"
    out.mkdir(exist_ok=True)
    assert 0 <= low < high <= len(sample)
    for i in range(low, high):
        record = sample[i]
        case = order[record["position"]]
        assert case["key"] == record["key"]
        actual = recorded(case)
        label = record["group"]
        actions = {s: data["move"] for s, data in record["options"].items()}
        dest = out / f"{i:04d}.json"
        if dest.exists():
            row = json.loads(dest.read_bytes())
            assert (
                row["key"] == case["key"] and row["actual"] == actual and row["actions"] == actions
            )
            continue
        groups = {}
        for cap in design["ordinary_nodes"]:
            base = measure(root, api, cfg, case["moves"], cap)
            opened = root["opens"](case, base["move"])
            after = {
                t: measure(root, api, cfg, case["moves"] + [actions[t]], cap)
                for t in ("open", "closed")
            }
            # The side to move in each child is the opponent.
            delta = None
            if all(e["unit"] == "cp" for e in after.values()):
                delta = after["closed"]["score"] - after["open"]["score"]
            groups[str(cap)] = dict(root=base, opens=opened, answers=after, delta=delta)
        with dest.open("x") as f:
            json.dump(
                dict(
                    key=case["key"],
                    group=label,
                    actual=actual,
                    actual_open=root["opens"](case, actual),
                    actions=actions,
                    budgets=groups,
                ),
                f,
                separators=(",", ":"),
            )
        print(i, flush=True)


if __name__ == "__main__":
    run(Path(sys.argv[1]), sys.argv[2], *map(int, sys.argv[3:]))
