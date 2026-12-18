"""Recount the older 282 leads, including the games finished by other evaluators."""

import json
import runpy
import sys
from hashlib import sha256
from pathlib import Path


def compare(records, policy, stage, restrict):
    wins, losses = [], []
    for row, hit in records:
        if restrict and not hit:
            continue
        score = row["original"] if policy == "original" else row["score"][policy]
        if score == 0.5:
            continue
        assert score in (0, 1)
        (wins if score else losses).append(row[stage])
    assert wins and losses
    n = len(wins) * len(losses)

    def rate(k):
        return (
            sum((a[k] > b[k]) + 0.5 * (a[k] == b[k]) for a in wins for b in losses) / n
        )

    return [len(wins), len(losses), rate("g"), rate("c")]


def study(base, games, nets, earlier):
    source = base / "direct-screlu-generation-leads"
    d = nets / "conversion"
    for filename in ("study.json", "replay.py"):
        assert (d / filename).read_bytes() == (source / filename).read_bytes()
    assert (earlier / "play.py").read_bytes() == (
        base / "direct-screlu-finishing-leads/play.py"
    ).read_bytes()
    rank = runpy.run_path(str(source / "diagnose.py"))
    matches = runpy.run_path(str(source / "replay.py"))
    data = (d / "probes.jsonl").read_bytes()
    assert (
        sha256(data).hexdigest()
        == "109f99c554b5f246d843d119854a8f7ae40764bfaeb481856ddb6c224c5e0744"
    )
    probes = [r for r in map(json.loads, data.splitlines()) if r["group"] == "g15"]
    cases = matches["inputs"](d, nets, earlier, "g15")[-1]
    rows = rank["assemble"](
        d, nets, earlier, base / "direct-screlu-vertical-exchange", "g15", probes
    )
    api = runpy.run_path(
        str(
            base.parent
            / "nnue-outcome-regression/nnue-outcome-regression-fit/placement_distance.py"
        )
    )
    value = runpy.run_path(
        str(
            base.parents[1] / "audits/gen3-network-against-v2-6-0-2026-12-06/analyze.py"
        )
    )["value"]
    scan = runpy.run_path(str(games / "front.py"))["scan"]

    points = []
    for row, pos in zip(rows, cases, strict=True):
        assert all(row["complete"].values())
        label, index, turn, role, level = pos["key"]
        pair = json.loads(
            Path("data/matches", label, "pairs", f"{index:020}.json").read_bytes()
        )
        moves = pair["opening"]["moves"] + [
            t["response"]["usi"] for t in pair["games"][turn - 1]["turns"]
        ]
        first, _ = scan(api, value, moves, len(pair["opening"]["moves"]), [1500])
        color, ply, lead, credit = first[1500]
        assert role == 1 and level == 1500
        hit = color == pos["side"]
        if hit:
            assert ply == len(pos["moves"]) and lead == pos["lead"]
        points.append((row, hit and lead - credit < 1500))
    assert len(points) == 282
    return {
        policy: {
            step: [compare(points, policy, step, flag) for flag in (False, True)]
            for step in ("static", "search")
        }
        for policy in ("original", "g", "c", "j", "v")
    }


if __name__ == "__main__":
    assert __debug__ and len(sys.argv) == 5
    print(json.dumps(study(*map(Path, sys.argv[1:])), indent=2))
