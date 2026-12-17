"""Attribute net foot-soldier and go-between capture credits to the starting kind of the captor.

Descriptive follow-up to front.py. Both models, every shared start, at the original first
+1,500 lead of the newly trained model where those credits made the difference.
"""

import json
import runpy
import sys
from collections import Counter
from pathlib import Path


def credit(track, api, price, moves, side):
    boards = api["parse_board"](api["START"])
    ledger = track(api, price, boards, moves, len(moves))[0]["end"]
    amounts = Counter()
    for who, r in enumerate(ledger):
        for event, count in r["targets"].items():
            group, victim = event.split(".")
            if victim in ("P", "I"):
                amounts[group] += (
                    count * price(victim, False) * (1 if who == side else -1)
                )
    return amounts


def describe(src, base, key):
    calc = runpy.run_path(str(src / "compare.py"))
    scan = runpy.run_path(str(src / "front.py"))["scan"]
    api = runpy.run_path(
        str(
            base.parent
            / "nnue-outcome-regression/nnue-outcome-regression-fit/placement_distance.py"
        )
    )
    price = runpy.run_path(
        str(
            base.parents[1] / "audits/gen3-network-against-v2-6-0-2026-12-06/analyze.py"
        )
    )["value"]
    events = runpy.run_path(str(base / "direct-screlu-capture-value/value.py"))
    check = runpy.run_path(
        str(base / "direct-screlu-integrated-vs-v360-nodes20000/depths.py")
    )["check"]
    point = runpy.run_path(str(base / "direct-screlu-combined-vs-v350-stc/fixed.py"))[
        "point"
    ]
    trial = json.loads((src / "combined.json").read_bytes())
    tags = [x["run"] for x in trial["assignments"][key]]
    trial["folders"] = {k: trial["folders"][k] for k in tags}
    assert len(trial["folders"]) == 2
    results = calc["collect"](trial, check, point)
    groups = {k: Counter() for k in ("all", "win", "loss", "draw")}
    for pair, rows in enumerate(zip(*(results[k] for k in tags), strict=True), 1):
        if any(None in row for row in rows):
            continue
        for tag, scores in zip(tags, rows, strict=True):
            path = Path(
                "data/matches", trial["folders"][tag], "pairs", f"{pair:020}.json"
            )
            game = json.loads(path.read_bytes())
            opening = game["opening"]["moves"]
            for j, score in enumerate(scores):
                moves = opening + [
                    t["response"]["usi"] for t in game["games"][j]["turns"]
                ]
                first, _ = scan(api, price, moves, len(opening), [1500])
                if 1500 not in first:
                    continue
                side, ply, lead, points = first[1500]
                if side != j or lead - points >= 1500:
                    continue
                obtained = credit(events["track"], api, price, moves[:ply], side)
                obtained.subtract(credit(events["track"], api, price, opening, side))
                assert sum(obtained.values()) == points
                for label in ["all", ["loss", "draw", "win"][score]]:
                    groups[label].update(obtained)
                    groups[label].update(n=1, credit=points, lead=lead)
    return {
        label: {k: r[k] for k in ("n", "lead", "credit", *events["GROUPS"])}
        for label, r in groups.items()
    }


if __name__ == "__main__":
    assert __debug__ and len(sys.argv) == 2
    d = Path(__file__).parent
    y = {key: describe(d, Path(sys.argv[1]), key) for key in ("fastc", "slowc")}
    print(json.dumps(y, indent=2))
