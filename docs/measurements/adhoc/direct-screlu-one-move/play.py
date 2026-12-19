"""Impose the selected move, then play once for each unique move in a given position."""

import json
import runpy
import sys
from contextlib import ExitStack
from hashlib import sha256
from pathlib import Path

HERE = Path(__file__).resolve().parent
PLAN = json.loads((HERE / "design.json").read_bytes())


def order(number):
    return sha256(f"minase-one-move-20261217/{number}".encode("ascii")).digest()


def tasks(base, games, ratings, destination):
    ranking = runpy.run_path(str(base / "direct-screlu-path-ranking/score.py"))
    assert PLAN["exclude"] == ranking["PLAN"]["exclude"] == [89]
    pools = {}
    for k in PLAN["labels"]:
        folder = destination if k == "y2" else ratings
        raw = (folder / (k + ".jsonl")).read_bytes()
        if k != "y2":
            assert sha256(raw).hexdigest() == PLAN["inputs"][k]
        pools[k] = [json.loads(s) for s in raw.splitlines()]
        assert len(pools[k]) == 796
    openings = sorted(set(range(1, 201)) - {89}, key=order)
    priority = set(openings[:100])
    cases = []
    for i, (item, pos) in enumerate(ranking["endpoints"](games)):
        number, leg = item["start"]["key"]
        assert number in openings
        path = item["network"]
        late = "C" if ((number in priority) == ((leg == 1) == (path == "G"))) else "G"
        choice = {}
        for k, batch in pools.items():
            row = batch[i]
            assert row["idx"] == item["idx"] and row["path"] == path
            assert row["state"] == pools["c"][i]["state"]
            best = choice[k] = row["search"]["best"]
            if k in ("g", "c"):
                assert item["after"][k.upper()]["moves"][0] == best
        key = [number, leg, path, late]
        cases.append((key, pos, choice))
    assert len(cases) == 796
    return cases


def configs(archive):
    binary = Path("target/match-cache") / PLAN["program"] / "minase"
    assert sha256(binary.read_bytes()).hexdigest() == PLAN["sha256"]
    assert PLAN["nodes"] == 20000 and PLAN["hash_mb"] == 32 and PLAN["threads"] == 1
    result = {}
    for name in "CG":
        digest = PLAN["networks"][name.lower()]
        net = archive / (digest + ".bin")
        assert sha256(net.read_bytes()).hexdigest() == digest
        result[name] = ({"net": digest}, str(binary), str(net.resolve()))
    return result


def main(base, games, archive, ratings, destination, first, last):
    assert __debug__
    cfg = configs(archive)
    cases = tasks(base, games, ratings, destination)
    if first == last == 0:
        print(len(cases), sum(len(set(x.values())) for _, _, x in cases))
        return
    assert 0 <= first < last <= len(cases)
    api = runpy.run_path(str(base / "direct-screlu-resignation/replay.py"))
    engine = runpy.run_path(str(base / "direct-screlu-vertical-exchange/choose.py"))["engine"]
    players = runpy.run_path(str(base / "direct-screlu-early-choice/play.py"))["players"]
    play = runpy.run_path(str(base / "direct-screlu-opening-files/continue.py"))["play"]
    for i in range(first, last):
        path = destination / f"records/{i:03d}.json"
        assert not path.exists()
        key, pos, choice = cases[i]
        games_by_move = {}
        for move in sorted(set(choice.values())):
            with ExitStack() as stack:
                pair = players(stack, engine, api, cfg, pos, key[3], "C")
                games_by_move[move] = play(
                    api, pair, pos["moves"], [move], PLAN["nodes"], pos["rules"]
                )
        record = {"key": key, "moves": choice, "games": games_by_move}
        with path.open("x") as stream:
            json.dump(record, stream, separators=(",", ":"))
        print(i, len(games_by_move), flush=True)


if __name__ == "__main__":
    main(*map(Path, sys.argv[1:6]), *map(int, sys.argv[6:]))
