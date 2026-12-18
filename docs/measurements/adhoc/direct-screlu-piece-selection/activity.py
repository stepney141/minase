"""Count the previously defined indicators in the reported prefix of each match."""

import json
import runpy
import subprocess
import sys
from collections import Counter
from pathlib import Path


def trace(api, src, replay, name, pairs):
    move, events, kirin, impact = [
        runpy.run_path(str(src / (part + ".py")))
        for part in ("mobility", "events", "kirin", "impact")
    ]
    folder = Path("data/matches", name)
    spec = json.loads((folder / "manifest.json").read_bytes())
    codes = ",".join(spec["canonical_rules"])
    start = api["parse_board"](api["START"])
    stats = [Counter(), Counter()]
    for lo in range(1, pairs + 1, 32):
        batch, marked, turns, obs = [], [], 0, 0
        for number in range(lo, min(lo + 32, pairs + 1)):
            pair = json.loads((folder / "pairs" / f"{number:020}.json").read_bytes())
            assert pair["pair_number"] == number
            for first, (g, color) in enumerate(zip(pair["games"], ["black", "white"], strict=True)):
                assert g["candidate_color"] == color
                moves = (pair["opening"]["moves"] + [t["response"]["usi"] for t in g["turns"]])[
                    :160
                ]
                sides = move["observe"](api, moves)
                life = events["events"](api, start, moves)
                for role, stat in enumerate(stats):
                    side = first ^ role
                    _, _, _, squares = kirin["game"](api, move["RAYS"], moves, side)
                    stat["observations"] += int(squares.sum())
                    stat["back"] += int(squares[84])
                    stat["edge"] += int(squares[:24].sum())
                    for pos, (kind, owner, _) in start.items():
                        if kind not in "rbo" or owner != side:
                            continue
                        tag = kind + str(api["owner_square"](side, *pos)[0])
                        piece = sides[side][tag]
                        assert piece["moved"] == life[pos].get("moved")
                        stat[kind + "_took"] += int("took" in life[pos])
                        stat[kind + "_lost"] += int("lost_before_moving" in life[pos])
                obs += sum(len(p["destinations"]) for group in sides for p in group.values())
                turns += len(moves)
                row = dict(side=first, moves=moves, first=sides[first], second=sides[first ^ 1])
                batch.append(json.dumps(row, separators=(",", ":")))
                marked.append(
                    dict(
                        valid=pair["category"] is not None,
                        candidate=color,
                        plies=len(moves),
                        outcome=g["termination"],
                    )
                )
        output = subprocess.check_output([replay, codes], text=True, input="\n".join(batch) + "\n")
        *rays, summary = output.splitlines()
        assert list(map(int, summary.split())) == [len(batch), turns, obs]
        for game, line in zip(marked, rays, strict=True):
            data = json.loads(line)
            for role, stat in enumerate(stats):
                flags, _, _ = impact["indicators"](game, data, bool(role))
                for k, value in zip(("rb", "r", "b", "o"), flags[2::3], strict=True):
                    stat[k + "_inactive"] += value
                stat["games"] += 1
    for stat in stats:
        assert stat["games"] == 2 * pairs
        assert max(stat["r_inactive"], stat["b_inactive"]) <= stat["rb_inactive"]
        assert stat["rb_inactive"] <= stat["r_inactive"] + stat["b_inactive"]
        assert stat["back"] + stat["edge"] <= stat["observations"] <= 40 * pairs
    return dict(name=name, pairs=pairs, sides=stats)


if __name__ == "__main__":
    module, src, replay, name, n = sys.argv[1:]
    print(json.dumps(trace(runpy.run_path(module), Path(src), replay, name, int(n))))
