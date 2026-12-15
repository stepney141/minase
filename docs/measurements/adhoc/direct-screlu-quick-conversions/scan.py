"""Stream full records of continuations to the short-win verifier."""

import json
import runpy
import sys
from pathlib import Path


def controls(probes):
    events = json.loads((probes / "summary.json").read_bytes())["forced"]
    assert len(events) == 4
    for t in events:
        folder = Path("data/matches", t["run"])
        meta = json.loads((folder / "manifest.json").read_bytes())
        pair = json.loads((folder / "pairs" / f"{t['pair']:020}.json").read_bytes())
        game = pair["games"][t["game"] - 1]
        moves = pair["opening"]["moves"] + [r["response"]["usi"] for r in game["turns"]]
        offer, win = t["forced"]
        assert len(moves) == t["ply"] + 3 and moves[-3] == offer and win == 3
        final = game["termination"]
        assert final["kind"] == "adjudicated_win"
        print(
            json.dumps(
                dict(
                    key=[offer, moves[-1]],
                    rules=",".join(meta["canonical_rules"]),
                    moves=moves,
                    start=t["ply"],
                    status=f"win {final['winner']} {final['reason'].lower()}",
                )
            )
        )


def emit(records, leads, nodes, label):
    play = runpy.run_path(str(records / "play.py"))
    design = json.loads((records / "design.json").read_bytes())
    assert label in play["labels"](design, 1, nodes)
    for i, r in enumerate(play["records"](design, leads, 1)):
        path = records / f"1-{nodes}" / f"{i:04d}-{label}.json"
        item = json.loads(path.read_bytes())
        assert item["key"] == r["key"] and item["label"] == label and item["nodes"] == nodes
        assert r["side"] == len(r["moves"]) % 2
        print(
            json.dumps(
                dict(
                    key=[r["key"], nodes, label],
                    rules=r["rules"],
                    start=len(r["moves"]),
                    moves=r["moves"] + item["moves"],
                    status=item["status"],
                )
            )
        )


if __name__ == "__main__":
    if sys.argv[1] == "controls":
        controls(Path(sys.argv[2]))
    else:
        emit(Path(sys.argv[1]), Path(sys.argv[2]), int(sys.argv[3]), sys.argv[4])
