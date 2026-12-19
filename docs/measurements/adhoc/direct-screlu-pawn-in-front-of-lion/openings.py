"""Select untouched lion and pawn squares, then obtain independent first moves."""

from hashlib import sha256
import json
from pathlib import Path
import re
import runpy
import sys


HERE = Path(__file__).resolve().parent
SQUARES = (("7j", "7i", "7h"), ("6c", "6d", "6e"))


def read(path):
    return json.loads(path.read_bytes())


def prefixes(plan):
    seeds, openings, lines = set(), set(), set()
    choices = []
    for key, (name, seed) in enumerate([[plan["avoid"], None], *plan["sources"]]):
        folder = Path("data/matches") / name
        spec = read(folder / "manifest.json")
        assert plan["rules"] == spec["rules_source"] == "lishogi"
        assert ",".join(spec["canonical_rules"]) == "L1,L2,P0,P3,R1,E1,E3"
        if key:
            assert spec["seed"] == seed
        assert len(list((folder / "pairs").glob("*.json"))) == 200
        for n in range(1, 201):
            entry = read(folder / "pairs" / f"{n:020d}.json")
            assert entry["pair_number"] == n
            moves = entry["opening"]["moves"]
            assert 8 <= len(moves) <= 12
            seeds.add(entry["pair_seed"])
            openings.add(entry["opening"]["seed"])
            lines.add(tuple(moves))
            assert len(seeds) == len(openings) == len(lines) == key * 200 + n
            if not key:
                continue
            lion, pawn, dest = SQUARES[len(moves) % 2]
            changed = set(re.findall(r"\d+[a-l]", " ".join(moves)))
            if changed.isdisjoint((lion, pawn, dest)):
                choices.append(dict(group=key, n=n, opening=moves, lion=lion, push=pawn + dest))
    return choices


def setup(base, nets):
    plan = read(HERE / "design.json")
    assert plan["threads"] == 1 and plan["nodes"] == 20000 and plan["hash_mb"] == 32
    assert plan["root_nodes"] == [20000, 200000] and plan["limit"] == 4096
    api = runpy.run_path(str(base / "direct-screlu-resignation/replay.py"))
    engine = runpy.run_path(str(base / "direct-screlu-vertical-exchange/choose.py"))["engine"]
    exe = Path("target/match-cache", plan["engine"], "minase")
    assert sha256(exe.read_bytes()).hexdigest() == plan["sha256"]
    cfg = {}
    for k, digest in plan["networks"].items():
        folder = Path("data/direct-screlu-evaluation") if k in "TO" else nets
        net = folder / (digest + ".bin")
        assert sha256(net.read_bytes()).hexdigest() == digest
        cfg[k] = ({"net": digest}, exe, str(net))
    return plan, api, engine, cfg


def choose(base, nets, out, stop):
    plan, api, engine, cfg = setup(base, nets)
    data = prefixes(plan)
    assert 0 <= stop <= len(data)
    rows = data[:stop] if stop else data
    for k, player in cfg.items():
        with engine(api, player, plan["rules"]) as proc:
            for row in rows:
                results = []
                for cap in plan["root_nodes"]:
                    api["send"](proc, "usinewgame")
                    moves = row["opening"]
                    trial = api["query"](proc, moves, "nodes " + str(cap))
                    d, unit, value, nodes, sequence = trial["depths"][-1]
                    assert trial["state"].startswith("state rules L1,L2,P0,P3,R1,E1,E3 board ")
                    assert 0 < nodes <= cap and sequence.split()[0] == trial["best"]
                    api["send"](proc, "moves")
                    (legal,) = api["read"](proc, "moves ")
                    assert row["push"] in legal.split()[1:] and trial["best"] in legal.split()[1:]
                    results.append([trial["best"], d, unit, int(value)])
                row[k] = results
        print(
            k, len(rows), [sum(z[k][i][0] == z["push"] for z in rows) for i in range(2)], flush=True
        )
    with out.open("x") as f:
        for row in rows:
            print(json.dumps(row), file=f)


if __name__ == "__main__":
    base, nets, out, stop = sys.argv[1:]
    choose(Path(base), Path(nets), Path(out), int(stop))
