"""Replay only games that reached the node limit before completing depth one."""
from contextlib import ExitStack
from hashlib import sha256
import json
from pathlib import Path
import runpy
import sys


def settings(plan, tag, folder, nets):
    m = json.loads((folder / "manifest.json").read_bytes())
    assert m["rules_source"] == "lishogi" and not m["ponder"] and m["max_ply"] == 4096
    changed = tag in plan["sensitivity"]["different_search"]
    build = plan["sensitivity"]["commit"] if changed else plan["commit"]
    exe = Path("target/match-cache") / build / "minase"
    digest = sha256(exe.read_bytes()).hexdigest()
    cfg = []
    for name, label in zip(["candidate", "baseline"], plan["labels"][tag], strict=True):
        w = plan["converted_sha256"][label]
        v = m[name]
        assert v["identity"]["hash"] == build and v["identity"]["sha256"] == digest
        assert v["network_sha256"] == w and v["limit"]["nodes"] == 20000
        assert m["hash_mb"][name] == 256 and m["engine_threads"][name] == 1
        net = nets / (w + ".bin")
        assert sha256(net.read_bytes()).hexdigest() == w
        cfg.append((exe, net))
    return cfg, ",".join(m["canonical_rules"])


def repeat(engine, api, replay, cfg, rules, start, game, target, budget):
    through = target["ply"]
    original = [t["response"]["usi"] for t in game["turns"]]
    history = start.copy()
    with ExitStack() as stack:
        actors = [stack.enter_context(engine(*c)) for c in cfg]
        for p in actors:
            api["send"](p, "usinewgame")
        if game["candidate_color"] == "white":
            actors.reverse()
        for k, turn in enumerate(game["turns"], len(start)+1):
            limit = budget if k == through else 20000
            p = actors[len(history) % 2]
            api["send"](p, "position startpos moves " + " ".join(history), "moves",
                        f"go nodes {limit}")
            legal, *lines = api["read"](p, "bestmove ")
            choices = legal.split()
            move = lines[-1].split()[1]
            assert choices[0] == "moves" and move in choices[1:]
            rows = [s.split() for s in lines if s.startswith("info depth ")]
            assert all(int(r[2]) == j for j, r in enumerate(rows, 1))
            if not rows:
                assert move == choices[1] and "info string stop nodes" in lines
            else:
                assert rows[-1][rows[-1].index("pv")+1] == move
            if k < through or budget == 20000:
                assert move == turn["response"]["usi"], (k, move, turn)
                if turn["evaluation"] is None:
                    assert not rows
                else:
                    assert int(rows[-1][2]) == turn["evaluation"]["depth"]
            if k == through:
                assert turn["evaluation"] is None and choices[1] == target["best"]
                break
            history.append(move)
        assert len(history) == through - 1
        game_after = replay["play"](api, actors, history, [move], 20000, rules)
        course = history[len(start):] + game_after["moves"]
        if budget == 20000:
            assert original == course
        return dict(best=move, first=choices[1], legal=len(choices)-1,
                    depth=len(rows), first_nodes=int(rows[0][rows[0].index("nodes")+1])
                    if rows else None, result=game_after)


def run(base, source, nets, report, directory):
    engine = runpy.run_path(str(base / "direct-screlu-pv-cutoffs/measure.py"))["engine"]
    api = runpy.run_path(str(base / "direct-screlu-resignation/replay.py"))
    replay = runpy.run_path(str(base / "direct-screlu-opening-files/continue.py"))
    config = json.loads(source.read_bytes())
    for tag, data in report.items():
        if not data["cases"]:
            continue
        folder = Path("data/matches") / config["folders"][tag]
        cfg, rules = settings(config, tag, folder, nets)
        for case in data["cases"]:
            n, g = case["n"], case["game"]
            rec = json.loads((folder / "pairs" / f"{n:020d}.json").read_bytes())
            game = rec["games"][g-1]
            for t in case["targets"]:
                for budget in [20000, 80000, 1280000]:
                    f = directory / f'{tag}-{n}-{g}-{t["ply"]}-{budget}.json'
                    assert not f.exists()
                    result = repeat(engine, api, replay, cfg, rules, rec["opening"]["moves"],
                                  game, t, budget)
                    with f.open("x") as out:
                        json.dump(result, out, separators=(",", ":"))
                    print(f.stem, flush=True)


if __name__ == "__main__":
    base, source, nets, report, directory = map(Path, sys.argv[1:])
    run(base, source, nets, json.loads(report.read_bytes()), directory)
