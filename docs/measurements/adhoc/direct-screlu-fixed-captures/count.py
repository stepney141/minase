"""Account for the value of material by starting piece against the same opponent."""

import hashlib
import json
import math
import runpy
import statistics
import sys
from pathlib import Path


def totals(snap):
    home, away = [s["ledger"] for s in snap]

    def change(t):
        return sum(p - l for _, p, l in t.values())

    groups = {"RB": ["R", "B"], "O": ["O"], "N": ["N"], "other": ["Q", "H", "D", "rest"]}
    assert sorted(k for roles in groups.values() for k in roles) == sorted(away)
    row = {}
    for target, roles in groups.items():
        for i, field in enumerate(("take", "promotion", "loss")):
            row[target + "_" + field] = sum(away[k][i] for k in roles)
        row[target + "_opposing_promotion"] = sum(home[k][1] for k in roles)
        row[target + "_net"] = sum(away[k][0] + away[k][1] - away[k][2] - home[k][1] for k in roles)
    row["balance"] = change(away) - change(home)
    assert row["balance"] == sum(row[g + "_net"] for g in groups)
    return row


def per_pair(raw, ply):
    hands = [totals(g[ply]) for g in raw]
    assert len(hands) == 2
    return {k: (hands[0][k] + hands[1][k]) / 2 for k in hands[0]}


def summary(before, after):
    differences = [y - x for x, y in zip(before, after, strict=True)]
    mu = statistics.mean(differences)
    se = statistics.stdev(differences) / math.sqrt(len(differences))

    def bounds(z):
        return [mu - z * se, mu + z * se]

    return {
        "before": statistics.mean(before),
        "after": statistics.mean(after),
        "delta": mu,
        "interval": bounds(1.96),
        "adjusted": bounds(statistics.NormalDist().inv_cdf(1 - 0.05 / 18)),
    }


def data(base, combined, mob, work):
    study = json.loads((Path(__file__).parent / "study.json").read_bytes())
    assert hashlib.sha256(combined.read_bytes()).hexdigest() == study["source"]
    plan = json.loads(combined.read_bytes())
    docs = base.parent.parent
    api = runpy.run_path(
        str(
            docs
            / "measurements/nnue-outcome-regression/nnue-outcome-regression-fit/placement_distance.py"
        )
    )
    legacy = runpy.run_path(str(docs / "audits/gen3-network-against-v2-6-0-2026-12-06/analyze.py"))
    account = runpy.run_path(str(base / "direct-screlu-capture-value/value.py"))
    result = {}
    for left, right in study["pairs"]:
        assert plan["back"][right] == left
        assert plan["labels"][left][0] == plan["labels"][right][0] == "c"
        games, starts = [], []
        for tag in (left, right):
            name = plan["folders"][tag]
            root = Path("data/matches") / name / "pairs"
            openings = [
                json.loads((root / f"{i:020d}.json").read_bytes())["opening"] for i in range(1, 201)
            ]
            starts.append(openings)
            account["calculate"](work, name, api, legacy, mob, None, False)
            games.append(json.loads((work / (name + ".json")).read_bytes()))
        assert starts[0] == starts[1]
        assert all(len(rows) == 200 for rows in games)
        result[right] = {}
        for ply in ("100", "160"):
            a, b = [[per_pair(pair, ply) for pair in g] for g in games]
            result[right][ply] = {k: summary([r[k] for r in a], [r[k] for r in b]) for k in a[0]}
    with (work / "changes.json").open("x") as f:
        json.dump(result, f, indent=2, allow_nan=False)


if __name__ == "__main__":
    assert __debug__
    data(*map(Path, sys.argv[1:]))
