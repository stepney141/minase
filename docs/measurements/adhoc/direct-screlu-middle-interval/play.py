"""Apply each weight for 60 plies at the same starting points as the one-move comparison."""

import json
import runpy
import sys
from contextlib import ExitStack
from hashlib import sha256
from pathlib import Path

PLAN = json.loads(Path(__file__).with_name("design.json").read_bytes())


def inputs(base, games, ratings, prior):
    previous = base / "direct-screlu-one-move"
    assert sha256((previous / "design.json").read_bytes()).hexdigest() == PLAN["prior_design"]
    assert sha256((prior / "y2.jsonl").read_bytes()).hexdigest() == PLAN["y2"]
    history = (prior / "scores.jsonl").read_bytes()
    assert sha256(history).hexdigest() == PLAN["prior_scores"]
    api = runpy.run_path(str(previous / "play.py"))
    for k in ("nodes", "threads", "hash_mb"):
        assert api["PLAN"][k] == PLAN[k]
    assert PLAN["plies"] == 60
    cases = api["tasks"](base, games, ratings, prior)
    old = [json.loads(row) for row in history.splitlines()]
    for (key, task, choices), row in zip(cases, old, strict=True):
        assert row["key"] == key and row["choices"] == choices
        assert task["side"] == 2 - key[1] and len(task["moves"]) == 120 + task["side"]
    return api, cases, old


def configs(previous, archive):
    cfg = previous["configs"](archive)
    for name in PLAN["labels"]:
        digest = previous["PLAN"]["networks"][name]
        path = archive / (digest + ".bin")
        assert sha256(path.read_bytes()).hexdigest() == digest
        cfg[name] = ({"net": digest}, cfg["C"][1], str(path.resolve()))
    assert cfg["C"] == cfg["c"] and cfg["G"] == cfg["g"]
    return cfg


def main(base, games, archive, ratings, prior, destination, lo, hi):
    assert __debug__ and 0 <= lo <= hi <= 796
    prev, cases, _ = inputs(base, games, ratings, prior)
    cfg = configs(prev, archive)
    api = runpy.run_path(str(base / "direct-screlu-resignation/replay.py"))
    engine = runpy.run_path(str(base / "direct-screlu-vertical-exchange/choose.py"))["engine"]
    early = runpy.run_path(str(base / "direct-screlu-early-choice/play.py"))
    follow = runpy.run_path(str(base / "direct-screlu-opening-files/continue.py"))
    nodes = PLAN["nodes"]
    for i in range(lo, hi):
        path = destination / f"records/{i:03d}.json"
        assert not path.exists()
        key, task, choices = cases[i]
        lines = {}
        for label in PLAN["labels"]:
            with ExitStack() as stack:
                pair = early["players"](stack, engine, api, cfg, task, label, "C")
                moves, status, zero = early["play_until"](
                    api, follow["end_state"], pair, task, nodes
                )
            assert moves[0] == choices[label] and len(moves) <= PLAN["plies"]
            prefix = task["moves"] + moves
            entry = {"moves": moves, "status": status, "zero": zero}
            if status == "ongoing":
                assert len(moves) == PLAN["plies"]
                with ExitStack() as stack:
                    pair = early["players"](stack, engine, api, cfg, task, key[3], "C")
                    entry["rest"] = follow["play"](api, pair, prefix, [], nodes, task["rules"])
            lines[label] = entry
        with path.open("x") as f:
            json.dump({"key": key, "games": lines}, f, separators=(",", ":"))
        print(i, len(lines), flush=True)


if __name__ == "__main__":
    main(*map(Path, sys.argv[1:7]), *map(int, sys.argv[7:]))
