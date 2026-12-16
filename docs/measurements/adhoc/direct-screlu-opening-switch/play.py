"""Keep the opponent's history when restarting one side after 60 or 61 plies."""
from contextlib import contextmanager
from hashlib import sha256
import json
from pathlib import Path
import runpy
import subprocess
import sys

PLAN = json.loads(Path(__file__).with_name("design.json").read_bytes())


def source():
    src = PLAN["input"]
    folder = Path("data/matches") / src["name"]
    spec = json.loads((folder / "manifest.json").read_bytes())
    assert spec["seed"] == src["seed"] and src["pairs"] == 200
    assert spec["rules_source"] == "lishogi" and spec["canonical_rules"] == PLAN["rules"].split(",")
    assert not spec["ponder"] and spec["max_ply"] == PLAN["limit"] == 4096
    for side, label in [("candidate", "C"), ("baseline", "G")]:
        part = spec[side]
        assert part["identity"]["hash"] == src[side]
        assert part["identity"]["sha256"] == PLAN["engines"][label]
        assert part["network_sha256"] == PLAN["networks"][label]
        assert part["limit"]["nodes"] == src["nodes"] == PLAN["nodes"] == 20000
        assert spec["hash_mb"][side] == src["hash_mb"] == PLAN["hash_mb"] == 256
        assert spec["engine_threads"][side] == PLAN["threads"] == 1
    return folder / "pairs"


def opening(source_dir, idx):
    number, game = divmod(idx, 2)
    p = json.loads((source_dir / f"{number+1:020d}.json").read_bytes())
    assert p["pair_number"] == number + 1
    moves = p["opening"]["moves"]
    assert 8 <= len(moves) <= 12
    assert [g["candidate_color"] for g in p["games"]] == ["black", "white"]
    side = 1 - game
    turns = p["games"][game]["turns"][:60 + side - len(moves)]
    return moves, side, [t["response"]["usi"] for t in turns]


def load(base):
    api = runpy.run_path(str(base / "direct-screlu-resignation/replay.py"))
    replay = runpy.run_path(str(base / "direct-screlu-opening-files/continue.py"))
    cfg = {}
    for side, label in [("candidate", "C"), ("baseline", "G")]:
        name = PLAN["input"][side]
        binary = Path("target/match-cache") / name / "minase"
        assert sha256(binary.read_bytes()).hexdigest() == PLAN["engines"][label]
        net = Path("data/strength-20261213/resume-20261214/recipe-comparisons") / (
            PLAN["networks"][label] + ".bin"
        )
        cfg[label] = (binary, net)
    return api, replay, cfg


@contextmanager
def engine(api, cfg):
    exe, net = cfg
    with subprocess.Popen([exe, "--protocol", "usi"], stdin=subprocess.PIPE,
                          stdout=subprocess.PIPE, text=True) as p:
        try:
            api["setup"](p, net, PLAN["resign_value"], PLAN["hash_mb"])
            yield p
        finally:
            if p.poll() is None:
                api["send"](p, "quit")
            if p.wait(timeout=15):
                raise ValueError((exe, p.returncode))


def episode(data, task, label):
    api, replay, cfg = data
    moves, side, recorded = task
    history = moves.copy()
    limit, rules = PLAN["nodes"], PLAN["rules"]
    with engine(api, cfg["C"]) as opponent:
        with engine(api, cfg[label]) as first:
            while len(history) < 60 + side:
                player = first if len(history) % 2 == side else opponent
                state = replay["end_state"](api, player, history, rules)
                if not state.endswith(" status ongoing"):
                    break
                report = api["query"](player, history, "nodes " + str(limit))
                assert report["state"] == state and report["best"] != "resign"
                assert 0 < report["depths"][-1][3] <= limit
                history.append(report["best"])
        prefix = history[len(moves):]
        if label == "G":
            assert prefix == recorded, (moves, prefix, recorded)
        with engine(api, cfg["C"]) as second:
            players = [opponent, opponent]
            players[side] = second
            return prefix, replay["play"](api, players, history, [], limit, rules)


def run(base, dest, label, lo, hi):
    assert label in PLAN["groups"] and 0 <= lo < hi <= 400
    folder = source()
    data = load(base)
    for idx in range(lo, hi):
        filename = dest / f"{idx:03d}-{label}.json"
        assert not filename.exists()
        task = opening(folder, idx)
        prefix, game = episode(data, task, label)
        with filename.open("x") as out:
            json.dump(dict(idx=idx, label=label, opening=task[0], side=task[1],
                           prefix=prefix, game=game), out, separators=(",", ":"))
        print(idx, label, len(prefix), len(game["moves"]), flush=True)


if __name__ == "__main__":
    base, dest, label, lo, hi = sys.argv[1:]
    run(Path(base), Path(dest), label, int(lo), int(hi))
