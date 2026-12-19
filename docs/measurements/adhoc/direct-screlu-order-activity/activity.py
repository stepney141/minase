"""Partition changes in piece activity and material by where the modified table is used."""

import hashlib
import json
from math import sqrt
from pathlib import Path
import runpy
from statistics import NormalDist, mean, stdev
import subprocess
import sys


def read(path):
    return json.loads(path.read_bytes())


def summarize(effects, adjusted):
    assert len(effects) == 200
    m = mean(effects)
    se = stdev(effects) / sqrt(200)
    half = (NormalDist().inv_cdf(1 - 0.05 / 8) if adjusted else 1.96) * se
    return [m, m - half, m + half]


def contrasts(arms):
    results = {}
    for label in arms[0][0]:
        x = [[pair[label] for pair in rows] for rows in arms]
        stat, order = [], []
        for uu, cu, uc, cc in zip(*x, strict=True):
            stat.append(((cu - uu) + (cc - uc)) / 2)
            order.append(((uc - uu) + (cc - cu)) / 2)
        out = dict(arms=list(map(mean, x)))
        out["score"] = summarize(stat, label == "inactive")
        out["order"] = summarize(order, label == "inactive")
        out["gap"] = summarize([s - o for s, o in zip(stat, order, strict=True)], False)
        results[label] = out
    return results


def sample(name, mob, ledger, legacy, engine, indicators, totals):
    root = Path("data/matches", name, "pairs")
    hands = (mob / (name + ".jsonl")).read_text().splitlines()
    rays = (mob / (name + ".rays.jsonl")).read_text().splitlines()
    assert len(hands) == len(rays) == 400 and len(ledger) == 200
    command, options = engine
    lines = ["usi", options.rstrip(), "setoption name USI_Hash value 2", "isready"]
    openings, expected, values = [], [], []
    for n, pair in enumerate(ledger, 1):
        rec = read(root / f"{n:020d}.json")
        openings.append(rec["opening"])
        slot = []
        for i, (game, trace) in enumerate(zip(rec["games"], pair, strict=True)):
            k = 2 * (n - 1) + i
            row = json.loads(hands[k])
            assert (row["pair"], row["game"], row["opening"]) == (n, i + 1, rec["opening"])
            assert row["candidate"] == game["candidate_color"] == ("black", "white")[i]
            flags = indicators(row, json.loads(rays[k]), False)[0]
            # totals scores the second side, while the candidate is first in this ledger.
            data = totals(trace["160"][::-1])
            data.update(inactive=flags[2], rook=flags[5], bishop=flags[8], kirin=flags[11])
            data["promote"] = data["RB_promotion"] - data["RB_opposing_promotion"]
            data["rest"] = data["balance"] - data["RB_net"]
            slot.append(data)
            moves = rec["opening"]["moves"] + [t["response"]["usi"] for t in game["turns"]]
            lines.extend(["usinewgame", legacy["position_command"](moves[:160]).rstrip(), "d"])
            expected.append((1 - 2 * i) * data["balance"])
        assert len(slot) == 2
        values.append({key: (slot[0][key] + slot[1][key]) / 2 for key in slot[0]})
    out = subprocess.run(
        command,
        input="\n".join(lines + ["quit"]) + "\n",
        capture_output=True,
        text=True,
        check=True,
    )
    assert (
        not out.stderr
        and "readyok" in out.stdout.splitlines()
        and "info string error" not in out.stdout
    )
    boards = [s.split()[1] for s in out.stdout.splitlines() if s.startswith("sfen ")]
    assert [legacy["material"](s) for s in boards] == expected
    return openings, values


def main(base, policy, mob, d, net):
    assert __debug__
    study = read(Path(__file__).with_name("study.json"))
    plan = read(policy)
    assert hashlib.sha256(policy.read_bytes()).hexdigest() == study["source"]
    assert plan["groups"] == study["groups"] and plan["rules"] == "lishogi"
    api = runpy.run_path(
        str(
            base.parent
            / "nnue-outcome-regression/nnue-outcome-regression-fit/placement_distance.py"
        )
    )
    legacy = runpy.run_path(
        str(base.parent.parent / "audits/gen3-network-against-v2-6-0-2026-12-06/analyze.py")
    )
    calculate = runpy.run_path(str(base / "direct-screlu-capture-value/value.py"))["calculate"]
    indicators = runpy.run_path(str(base / "direct-screlu-piece-mobility/impact.py"))["indicators"]
    totals = runpy.run_path(str(base / "direct-screlu-fixed-captures/count.py"))["totals"]
    engine = legacy["engine"](plan["commit"], plan["rules"], net)
    assert hashlib.sha256(net.read_bytes()).hexdigest() == plan["converted_sha256"]["c"]
    assert hashlib.sha256(Path(engine[0][0]).read_bytes()).hexdigest() == plan["binary"]
    starts, results = [], {}
    for group, tags in study["groups"].items():
        assert ["".join(plan["factors"][t]) for t in tags] == ["uu", "cu", "uc", "cc"]
        arms = []
        for tag in tags:
            name = plan["folders"][tag]
            calculate(d, name, api, legacy, mob, None, False)
            opening, values = sample(
                name, mob, read(d / (name + ".json")), legacy, engine, indicators, totals
            )
            starts.append(opening)
            arms.append(values)
        results[group] = contrasts(arms)
    assert all(a == starts[0] for a in starts)
    with (d / "results.json").open("x") as f:
        json.dump(results, f, indent=2, allow_nan=False)


if __name__ == "__main__":
    main(*map(Path, sys.argv[1:]))
