"""Compare only the dragon horse adjustment against one opponent on fixed human openings."""

import json
import runpy
import sys
from contextlib import ExitStack
from hashlib import sha256
from math import sqrt
from pathlib import Path
from statistics import NormalDist, mean, stdev


def setup(base, old):
    folder = base / "direct-screlu-human-openings"
    policy = json.loads(Path(__file__).with_name("study.json").read_bytes())
    assert (
        sha256((folder / "design.json").read_bytes()).hexdigest()
        == policy["source_design_sha256"]
    )
    assert (
        sha256((old / "starts.json").read_bytes()).hexdigest()
        == policy["source_starts_sha256"]
    )
    games = runpy.run_path(str(folder / "play.py"))
    design, rows = games["inputs"](old)
    return policy, design, rows, games


def play(base, old, dest, network, horse, budget, first, stop):
    policy, design, rows, games = setup(base, old)
    assert budget in design["budgets"] and 0 <= first < stop <= len(rows)
    assert sha256(horse.read_bytes()).hexdigest() == policy["horse"]
    cfg = games["settings"](design, network)
    src, exe, _ = cfg[0]
    cfg[0] = ({**src, "net": policy["horse"]}, exe, str(horse))
    api = runpy.run_path(str(base / "direct-screlu-resignation/replay.py"))
    engine = runpy.run_path(str(base / "direct-screlu-vertical-exchange/choose.py"))[
        "engine"
    ]
    run = runpy.run_path(str(base / "direct-screlu-opening-files/continue.py"))["play"]
    folder = dest / str(budget)
    folder.mkdir(exist_ok=True)
    rules = design["rules"]
    for i in range(first, stop):
        prefix = rows[i]["moves"]
        for side in (0, 1) if i % 2 else (1, 0):
            with ExitStack() as stack:
                players = [
                    stack.enter_context(engine(api, cfg[p ^ side], rules))
                    for p in (0, 1)
                ]
                result = run(api, players, prefix, [], budget, rules)
            assert result["moves"]
            game = dict(index=i, side=side, nodes=budget, prefix=prefix, **result)
            with (folder / f"{i:03}-{side}.json").open("x") as out:
                json.dump(game, out, separators=(",", ":"))
        print(i, flush=True)


def read(helpers, root, budget, starts, rules, tools):
    verify, referee, position, base, mobility = tools
    _, games = helpers["load"](root, starts, budget, rules, referee, verify)
    scores, stats = helpers["summarize"](games)
    counts = []
    for i in range(0, len(games), 2):
        pair = games[i : i + 2]
        flags = helpers["activity"](pair, position, base, mobility, rules)["effects"]
        counts.append({k: v["count"][0] for k, v in flags.items()})
    return scores, stats, counts


def estimate(values):
    n = len(values)
    diff = mean(values)
    half = NormalDist().inv_cdf(1 - 0.05 / 36) * stdev(values) / sqrt(n)
    return {"contrast": diff, "interval": [diff - half, diff + half]}


def compare(data):
    common = sorted(set.intersection(*(set(v[0]) for v in data.values())))
    if len(common) < 2:
        raise ValueError("too few complete pairs")
    result = {"common": common}
    for budget in (20000, 80000):
        a, source, before = data[budget, "source"]
        b, horse, after = data[budget, "horse"]
        assert len(before) == len(after) == 200
        score = estimate([b[i] - a[i] for i in common])
        score["bounds"] = [
            horse["bounds"][0] - source["bounds"][1],
            horse["bounds"][1] - source["bounds"][0],
        ]
        metrics = {}
        for key in before[0]:
            left = [v[key] for v in before]
            right = [v[key] for v in after]
            assert set(left + right) <= {0, 1, 2}
            diff = estimate([(y - x) / 2 for x, y in zip(left, right, strict=True)])
            metrics[key] = dict(counts=[sum(left), sum(right)], **diff)
        assert len(metrics) == 8
        result[str(budget)] = {
            "source": source,
            "horse": horse,
            "score": score,
            "metrics": metrics,
        }
    return result


def report(base, old, dest, api, referee, mobility):
    _, design, rows, _ = setup(base, old)
    helpers = runpy.run_path(str(base / "direct-screlu-human-openings/report.py"))
    verify = runpy.run_path(str(base / "direct-screlu-vertical-exchange/paired.py"))[
        "verify"
    ]
    tools = verify, referee, runpy.run_path(str(api)), base, mobility
    data = {}
    for budget in design["budgets"]:
        for name, root in (("source", old), ("horse", dest)):
            data[budget, name] = read(
                helpers, root, budget, rows, design["rules"], tools
            )
    print(json.dumps(compare(data), allow_nan=False))


if __name__ == "__main__":
    if not __debug__:
        raise RuntimeError("validation requires assertions")
    if sys.argv[1] == "play":
        play(*map(Path, sys.argv[2:7]), *map(int, sys.argv[7:]))
    elif sys.argv[1] == "report":
        report(*map(Path, sys.argv[2:]))
    else:
        raise ValueError("expected play or report")
