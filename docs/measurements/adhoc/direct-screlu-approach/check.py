"""Cross-check leads by full move replay and save the exact initial histories."""

import json
import subprocess
import sys
from pathlib import Path


def collect(folder, program, name):
    results = [json.loads(s) for s in (folder / (name + ".leads.jsonl")).read_bytes().splitlines()]
    matches = Path("data/matches", name)
    settings = json.loads((matches / "manifest.json").read_bytes())
    rules = ",".join(settings["canonical_rules"])
    seeds = {}
    games = {}
    items = []
    schedule = []
    for path in sorted((matches / "pairs").glob("*.json")):
        pair = json.loads(path.read_bytes())
        if pair["category"] is None:
            continue
        number = pair["pair_number"]
        opening = pair["opening"]["moves"]
        seeds[number] = pair["opening"]["seed"]
        for index, game in enumerate(pair["games"], 1):
            moves = opening + [t["response"]["usi"] for t in game["turns"]]
            games[number, index] = (game, moves)
            schedule.append((number, index))
            items.append(json.dumps(dict(rules=rules, opening=len(opening), moves=moves)))
    outputs = subprocess.check_output(
        [program], input="\n".join(items) + "\n", text=True
    ).splitlines()
    for (number, index), ans, (check_n, check_i, rows) in zip(
        schedule, outputs, results, strict=True
    ):
        assert (number, index) == (check_n, check_i)
        game, moves = games[number, index]
        act = game["termination"]
        for (side, limit, ply, lead, enemy, near), r in zip(json.loads(ans), rows, strict=True):
            color = ("black", "white")[side]
            outcome = (
                "D"
                if act["kind"] == "adjudicated_draw"
                else ("W" if act["winner"] == color else "L")
            )
            assert r == dict(
                role=int(color != game["candidate_color"]),
                threshold=limit,
                ply=ply,
                lead=lead,
                near=near,
                enemy=enemy,
                result=outcome,
                remain=len(moves) - ply,
            )
            assert (
                ply % 2 == side
                and game["turns"][ply - (len(moves) - len(game["turns"]))]["side"] == color
            )
            yield dict(
                key=[name, number, index, r["role"], limit],
                rules=rules,
                moves=moves[:ply],
                cluster=[seeds[number], number],
                side=side,
                near=near,
                lead=lead,
                enemy=enemy,
            )


def run(folder, program):
    for name, table in map(json.loads, (folder / "series.jsonl").read_bytes().splitlines()):
        cases = list(collect(folder, program, name))
        assert [sum(r["key"][3:] == [t["role"], t["threshold"]] for r in cases) for t in table] == [
            t["n"] for t in table
        ]
        with (folder / (name + ".checked.jsonl")).open("x") as out:
            for record in cases:
                print(json.dumps(record, separators=(",", ":")), file=out)
        print(name, len(cases), flush=True)


if __name__ == "__main__":
    run(*map(Path, sys.argv[1:]))
