"""Measure whether the original lion takes a pawn or go-between when given a choice."""

import hashlib
import json
import runpy
import sys
from contextlib import ExitStack
from pathlib import Path


def choices(api, mover, board, legal):
    actions = {}
    for move in legal:
        src, *dest = [(int(f), api["RANKS"].index(r)) for f, r in api["SQ"].findall(move)]
        assert 1 <= len(dest) <= 2
        k, side, raised = board[src]
        assert mover == side
        if k != "N" or raised:
            continue
        captures = []
        for pos in dest:
            if pos == src or pos not in board:
                continue
            kind, other, promoted = board[pos]
            assert other != mover
            captures.append(("+" if promoted else "") + kind)
        if set(captures) & {"P", "I"}:
            actions[move] = captures
    return actions


def check():
    # Directed checks include an intermediate capture and return, double capture,
    # a promoted kirin, and targets which are already promoted.
    from re import compile

    a = dict(RANKS="abcdefghijkl", SQ=compile(r"(\d+)([a-l])"))
    b = {
        (8, 4): ("N", 0, False),
        (7, 4): ("I", 1, False),
        (6, 4): ("B", 1, False),
        (8, 5): ("P", 1, True),
        (6, 3): ("O", 0, True),
        (7, 5): ("P", 1, False),
    }
    turns = ["8e7e8e", "8e7e6e", "8e8f", "6d7e", "8e7f", "8e7e7f"]
    assert choices(a, 0, b, turns) == {
        "8e7e8e": ["I"],
        "8e7e6e": ["I", "B"],
        "8e7f": ["P"],
        "8e7e7f": ["I", "P"],
    }


def digest(p):
    return hashlib.sha256(p.read_bytes()).hexdigest()


def records(cfg, h, part, unc, more):
    other = "a7ad19ecd8f4d0d2798c2719ae0ce80e8574e082960f8275c0b0e02946d81273"
    raw = "d45c5cb256bf20f9aa9c5357154eed5296e88c820f2f96edd00423cfdb505264"
    sample = h / "selected.jsonl"
    assert digest(sample) == cfg["input"]
    assert digest(more / "direct-20000.jsonl") == digest(h / (cfg["included"] + ".jsonl"))
    saved = dict(
        none=unc / (raw + ".jsonl"),
        two=part / (other + ".jsonl"),
        rest=part / (cfg["excluded"] + ".jsonl"),
        all=h / (cfg["included"] + ".jsonl"),
        gen3=more / "gen3-20000.jsonl",
        trial=more / "trial-20000.jsonl",
        all8=more / "direct-80000.jsonl",
        gen38=more / "gen3-80000.jsonl",
        trial8=more / "trial-80000.jsonl",
    )
    with ExitStack() as opened:
        lines = [opened.enter_context(p.open()) for p in [sample, *saved.values()]]
        for i, items in enumerate(zip(*lines, strict=True)):
            row, *players = map(json.loads, items)
            assert len(row["moves"].split()) == row["stage"] + row["player"]
            assert all((p["stage"], p["game"]) == (row["stage"], row["game"]) for p in players)
            yield i, row, dict(zip(saved, players, strict=True))
        assert i + 1 == 11273


def gather(d, study, notation, score, h, part, unc, more):
    cfg = json.loads((Path(__file__).with_name("design.json")).read_bytes())
    engine = Path("target/match-cache", cfg["engine"], "minase")
    assert digest(engine) == cfg["sha256"]
    measure = runpy.run_path(str(study))
    api = runpy.run_path(str(notation))
    model = runpy.run_path(str(score))
    net = Path("data/direct-screlu-evaluation", cfg["included"] + ".bin")
    stats = {40: 0, 100: 0}
    with measure["start"](engine, net) as p, (d / "sample.jsonl").open("x") as out:
        for i, row, saved in records(cfg, h, part, unc, more):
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
            c = row["player"]
            assert (
                lines[0]
                == f"state rules L1,L2,P0,P3,R1,E1,E3 board {row['board']} {'bw'[c]} status ongoing"
            )
            legal = measure["only"](lines, "moves ").split()
            assert row["move"] in legal
            assert all(r["legal"] == len(legal) and r["best"] in legal for r in saved.values())
            board = {(f, r): (k, int(not b), t) for f, r, k, b, t in model["pieces"](row["board"])}
            targets = choices(api, c, board, legal)
            stats[row["stage"]] += 1
            if targets:
                chosen = {n: p["best"] for n, p in saved.items()}
                chosen["human"] = row["move"]
                case = dict(
                    index=i,
                    stage=row["stage"],
                    game=row["game"],
                    row=row,
                    legal=legal,
                    targets=targets,
                    chosen=chosen,
                )
                print(json.dumps(case, separators=(",", ":")), file=out)
            if (i + 1) % 1000 == 0:
                print(i + 1, flush=True)
    assert stats == {40: 6495, 100: 4778}


def evaluate(d, study, key):
    cfg = json.loads((Path(__file__).with_name("design.json")).read_bytes())
    engine = Path("target/match-cache", cfg["engine"], "minase")
    assert digest(engine) == cfg["sha256"] and key in ("included", "excluded")
    measure = runpy.run_path(str(study))
    net = Path("data/direct-screlu-evaluation", cfg[key] + ".bin")
    with (
        measure["start"](engine, net) as p,
        (d / (key + ".jsonl")).open("x") as out,
        (d / "sample.jsonl").open() as inp,
    ):
        for i, line in enumerate(inp):
            case = json.loads(line)
            turn = measure["search"](p, case["row"])
            assert turn["best"] in case["legal"] and turn["legal"] == len(case["legal"])
            print(json.dumps(dict(index=case["index"], **turn), separators=(",", ":")), file=out)
            if (i + 1) % 500 == 0:
                print(key, i + 1, flush=True)


if __name__ == "__main__":
    check()
    if sys.argv[1] == "gather":
        gather(*map(Path, sys.argv[2:]))
    elif sys.argv[1] == "evaluate":
        evaluate(*map(Path, sys.argv[2:4]), sys.argv[4])
    else:
        raise ValueError(sys.argv)
