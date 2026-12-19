"""Trace the preceding and following half-moves for two conspicuous exchanges."""

import json
import runpy
import sys
from collections import Counter
from itertools import groupby
from pathlib import Path


def longest(a):
    return max([0] + [len(list(block)) for k, block in groupby(a) if k == 0])


def exchange(api, start, moves, record):
    board = {
        loc: (kind.upper(), owner, raised, loc) for loc, (kind, owner, raised) in start.items()
    }
    seen = {}
    out = []
    for ply, move in enumerate(moves[:161], 1):
        src, *route = [(int(f), api["RANKS"].index(r)) for f, r in api["SQ"].findall(move)]
        k, side, p, actor = board.pop(src)
        assert side == (ply - 1) % 2
        cur = dict(
            ply=ply,
            move=move,
            actor=actor,
            first=actor not in seen,
            before=("+" if p else "") + k,
            took=[],
            targets=[],
            selected=[],
        )
        seen.setdefault(actor, ply)
        for dest in route:
            if dest not in board:
                continue
            victim, owner, raised, tag = board.pop(dest)
            assert owner != side
            target = ("+" if raised else "") + victim
            cur["took"].append(target)
            cur["targets"].append(tag)
            if (k, target) not in {("R", "+H"), ("B", "R")} or ply > 160:
                continue

            def details(piece, s, org):
                f, _ = api["owner_square"](s, *org)
                reference = record[("first", "second")[s ^ (record["game"] - 1)]][
                    piece.lower() + str(f)
                ]
                assert seen.get(org) == reference["moved"]
                seq = reference["destinations"]
                # Include only turns before the capture in the 21..100 window.
                n = len(range(21 + s, min(101, ply), 2))
                return dict(
                    file=f,
                    at_home=org == (src if s == side else dest),
                    first_move=seen.get(org),
                    earlier20=longest(seq[:n]) >= 20,
                )

            cur["selected"].append(
                (k, target, side, tag, details(k, side, actor), details(victim, owner, tag))
            )
        board[route[-1]] = k, side, p or move.endswith("+"), actor
        out.append(cur)
    for pos, turn in enumerate(out):
        for kind, target, side, tag, actor, tgt in turn["selected"]:
            assert pos >= 1
            prev = out[pos - 1]
            reply = out[pos + 1] if pos + 1 < len(out) else None
            prev_target = prev["actor"] == tag
            yield dict(
                pair=record["pair"],
                game=record["game"],
                role=side ^ (record["game"] - 1),
                ply=pos + 1,
                category=kind + target,
                piece=turn["before"],
                first=turn["first"],
                start=actor,
                victim=tgt,
                prev=prev_target,
                newly_promoted=prev_target and prev["move"].endswith("+"),
                prev_took=prev["took"] if prev_target else [],
                recapture=reply is not None and turn["actor"] in reply["targets"],
                sequence=moves[max(pos - 2, 0) : pos + 3],
            )


def main(folder, notation, mob, name):
    api = runpy.run_path(str(notation))
    start = api["parse_board"](api["START"])
    data = []
    with (mob / (name + ".jsonl")).open() as f:
        for pair in range(1, 201):
            raw = json.loads(Path("data/matches", name, "pairs", f"{pair:020}.json").read_bytes())
            for g, game in enumerate(raw["games"], 1):
                record = json.loads(next(f))
                assert (record["pair"], record["game"]) == (pair, g)
                moves = raw["opening"]["moves"] + [m["response"]["usi"] for m in game["turns"]]
                assert len(moves) == record["plies"]
                data.extend(exchange(api, start, moves, record))
        assert not f.readline()
    ref = json.loads((folder / (name + ".json")).read_bytes())
    counts = Counter((rec["role"], rec["category"]) for rec in data)
    summary = {}
    for c in ("R+H", "BR"):
        for r in range(2):
            count = sum(g["160"][r]["targets"].get(c[0] + "." + c[1:], 0) for p in ref for g in p)
            assert counts[r, c] == count
            selected = [e for e in data if e["role"] == r and e["category"] == c]
            taken = Counter(x for e in selected for x in e["prev_took"])
            summary[str(r) + c] = dict(
                n=count,
                early=sum(e["ply"] <= 100 for e in selected),
                first=sum(e["first"] for e in selected),
                initial=sum(e["start"]["at_home"] for e in selected),
                previously_blocked=sum(e["start"]["earlier20"] for e in selected),
                victim_blocked=sum(e["victim"]["earlier20"] for e in selected),
                victim_unmoved=sum(e["victim"]["first_move"] is None for e in selected),
                prev=sum(e["prev"] for e in selected),
                just_promoted=sum(e["newly_promoted"] for e in selected),
                answered_capture=sum(bool(e["prev_took"]) for e in selected),
                recaptured=sum(e["recapture"] for e in selected),
                taken=dict(taken),
            )
    with (folder / (name + ".exchange.json")).open("x") as f:
        json.dump(dict(summary=summary, events=data), f, separators=(",", ":"))


if __name__ == "__main__":
    for name in sys.argv[4:]:
        main(*map(Path, sys.argv[1:4]), name)
        print(name, flush=True)
