"""Extract engine-only prefixes independently of human games or their recorded results."""

import json
import runpy
import sys
from pathlib import Path


def positions(api, config):
    for match, (name, seed) in enumerate(config["source"]):
        folder = Path("data/matches", name)
        meta = json.loads((folder / "manifest.json").read_bytes())
        assert seed == meta["seed"] and meta["canonical_rules"] == [
            "L1",
            "L2",
            "P0",
            "P3",
            "R1",
            "E1",
            "E3",
        ]
        for pair in range(1, 201):
            raw = json.loads((folder / "pairs" / f"{pair:020}.json").read_bytes())
            assert raw["pair_number"] == pair and len(raw["games"]) == 2
            for g, game in enumerate(raw["games"]):
                assert game["candidate_color"] == ("black", "white")[g]
                moves = raw["opening"]["moves"] + [r["response"]["usi"] for r in game["turns"]]
                board = {
                    p: (k.upper(), s, raised)
                    for p, (k, s, raised) in api["parse_board"](api["START"]).items()
                }
                for ply, mv in enumerate(moves[:102]):
                    side = ply % 2
                    if ply in (40, 41, 100, 101):
                        key = 800 * match + 4 * (pair - 1) + 2 * g + side + 1
                        yield (
                            dict(
                                game=key,
                                stage=ply - side,
                                player=side,
                                moves=" ".join(moves[:ply]),
                                role=side ^ g,
                                source=[name, pair, g + 1],
                                move=mv,
                            ),
                            board,
                        )
                    src, *route = [
                        (int(f), api["RANKS"].index(r)) for f, r in api["SQ"].findall(mv)
                    ]
                    k, c, raised = board.pop(src)
                    assert c == side and len(route) in (1, 2)
                    for dest in route:
                        if dest in board:
                            assert board.pop(dest)[1] != side
                    board[route[-1]] = k, c, raised or mv.endswith("+")


def sample(d, program, notation, legacy):
    src = Path(__file__).parent
    decision = json.loads((src / "separation.json").read_bytes())
    cfg = json.loads((src / "design.json").read_bytes())
    engine = Path("target/match-cache", cfg["engine"], "minase")
    net = Path("data/direct-screlu-evaluation", cfg["included"] + ".bin")
    choice = runpy.run_path(str(src / "choice.py"))
    assert choice["digest"](engine) == cfg["sha256"]
    measure = runpy.run_path(str(program))
    api = runpy.run_path(str(notation))
    parse = runpy.run_path(str(legacy))["pieces"]
    counts = {40: [0, 0], 100: [0, 0]}
    with measure["start"](engine, net) as p, (d / "sample.jsonl").open("x") as out:
        for i, (row, replayed) in enumerate(positions(api, decision)):
            print(
                "usinewgame",
                "position startpos moves " + row["moves"],
                "state",
                "moves",
                sep="\n",
                file=p.stdin,
                flush=True,
            )
            lines = measure["read_until"](p, "moves ")
            player = row["player"]
            current = lines[0].split()
            assert current[:4] == ["state", "rules", "L1,L2,P0,P3,R1,E1,E3", "board"]
            assert current[5:] == ["bw"[player], "status", "ongoing"]
            row["board"] = current[4]
            board = {(f, r): (k, int(not b), t) for f, r, k, b, t in parse(row["board"])}
            assert replayed == board
            legal = measure["only"](lines, "moves ").split()
            assert row["move"] in legal
            targets = choice["choices"](api, player, board, legal)
            counts[row["stage"]][row["role"]] += 1
            if targets:
                case = dict(
                    index=i,
                    stage=row["stage"],
                    game=row["game"],
                    row=row,
                    legal=legal,
                    targets=targets,
                    chosen=dict(recorded=row["move"]),
                )
                print(json.dumps(case, separators=(",", ":")), file=out)
            if (i + 1) % 500 == 0:
                print(i + 1, flush=True)
    print(counts)
    (d / "counts.json").write_text(json.dumps(counts))


if __name__ == "__main__":
    sample(*map(Path, sys.argv[1:]))
