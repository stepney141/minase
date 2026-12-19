"""Pair games by opening, opponent and color, keeping material and score together."""
from pathlib import Path
import json
import runpy
import sys


def grouped(base, mob, mode):
    pair = runpy.run_path(str(base / "direct-screlu-matched-activity/paired.py"))
    ab = base / "direct-screlu-two-opponents"
    study = runpy.run_path(str(ab / "compare.py"))
    policy = study["P"]
    archive = study["read"](base / "direct-screlu-archived-recipes/combined.json")
    jobs = study["read"](ab / "allocation.json")["jobs"]
    if mode == "archive":
        plan, names = archive, policy["discovery"]
    elif mode == "repeat":
        study["independent"](archive)
        plan, names = policy, policy["reused"] + policy["new_runs"]
    else:
        raise ValueError(mode)
    games = []
    for tag in names:
        study["check"](plan, tag, mode == "repeat", jobs)
        games.extend(pair["replay"](plan, tag, mob, base))
    stats = pair["summarize"](games)
    records = {}
    for g in games:
        if g["pair"] in stats["common"] and g["net"] in ("c", "u"):
            key = g["pair"], g["opponent"], g["side"]
            records.setdefault(key, {})[g["net"]] = [
                int(g["inactive"]), g["score"], min(160, g["plies"]), g["100"]["net"], g["160"]["net"]
            ]
    assert len(records) == 4 * len(stats["common"])
    return [[*key, data["c"], data["u"]] for key, data in sorted(records.items())]


def compare(rows, ply, column):
    # The corrected player alone had a rook or bishop inactive for at least 20 turns.
    reached = [(c, u) for *_, c, u in rows if c[0] and not u[0] and min(c[2], u[2]) >= ply]
    gaps = [c[1] - u[1] for c, u in reached if c[column] < u[column]]
    return dict(ply=ply, reached=len(reached), lower_material=len(gaps),
                higher_score=sum(x > 0 for x in gaps), equal_score=gaps.count(0),
                lower_score=sum(x < 0 for x in gaps), difference=sum(gaps))


if __name__ == "__main__":
    assert __debug__
    _, base, mob, mode = sys.argv
    rows = grouped(Path(base), Path(mob), mode)
    table = [compare(rows, 100, 3), compare(rows, 160, 4)]
    print(json.dumps(dict(groups=rows, table=table), allow_nan=False))
