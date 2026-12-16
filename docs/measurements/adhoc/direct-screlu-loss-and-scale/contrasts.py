"""Summarize paired head-to-head score advantages from the four 43-file comparisons."""

import json
from math import sqrt
from pathlib import Path
from statistics import NormalDist, mean, stdev


def read(path):
    return json.loads(path.read_bytes())


def records(design):
    folders = [Path("data/matches", design["tags"][k]) for k in design["order"]]
    for n in range(1, 201):
        raw = [read(folder / "pairs" / f"{n:020d}.json") for folder in folders]
        values = []
        for pair in raw:
            assert n == pair["pair_number"] and pair["opening"] == raw[0]["opening"]
            assert pair["pair_seed"] == raw[0]["pair_seed"]
            outcomes = []
            for g, ref, side in zip(
                pair["games"], raw[0]["games"], ("black", "white"), strict=True
            ):
                assert side == g["candidate_color"]
                assert (
                    g["candidate_seed"] == ref["candidate_seed"]
                    and g["baseline_seed"] == ref["baseline_seed"]
                )
                t = g["termination"]
                if t["kind"] == "cutoff":
                    outcomes.append(None)
                elif t["kind"] == "adjudicated_draw":
                    outcomes.append(0.5)
                else:
                    assert t["kind"] == "adjudicated_win" and t["winner"] in (
                        "white",
                        "black",
                    )
                    outcomes.append(int(t["winner"] == side))
            expected = None if None in outcomes else 2 * sum(outcomes)
            assert pair["category"] == expected
            values.append(outcomes)
        yield n, values


def analyze(all_rows, weights, groups):
    complete = []
    lower = upper = 0
    terms = []
    for n, values in all_rows:
        outcome = [
            (weight / 2, score)
            for weight, pair in zip(weights, values, strict=True)
            for score in pair
        ]
        val = sum(w * (x - 0.5) for w, x in outcome if x is not None)
        radius = sum(abs(w) * 0.5 for w, x in outcome if x is None)
        lower += val - radius
        upper += val + radius
        if all(x is not None for w, x in outcome):
            complete.append(val)
            terms.append(list(map(mean, values)))
    m = mean(complete)
    se = stdev(complete) / sqrt(len(complete))

    def bounds(mult):
        z = NormalDist().inv_cdf(1 - 0.025 / mult)
        return [m - z * se, m + z * se]

    return {
        "pairs": len(complete),
        "means": list(map(mean, zip(*terms, strict=True))),
        "effect": m,
        "se": se,
        "interval": bounds(1),
        "joint": bounds(groups),
        "all_200": [lower / 200, upper / 200],
    }


def main():
    design = read(Path(__file__).with_name("design.json"))
    rows = list(records(design))
    k = len(design["effects"])
    report = {
        name: analyze(rows, weights, k) for name, weights in design["effects"].items()
    }
    print(json.dumps(report, indent=2, allow_nan=False))


if __name__ == "__main__":
    main()
