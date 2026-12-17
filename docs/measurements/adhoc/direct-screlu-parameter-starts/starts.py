"""Apply the earlier material and one-move criteria to the new set of starts."""
import json
import runpy
import sys
from hashlib import sha256
from pathlib import Path
from statistics import NormalDist, mean, stdev


def rows(plan, names, starts, src):
    read, score = src["read"], src["score"]
    data = {}
    for tag in names:
        path = Path("data/matches", plan["folders"][tag])
        manifest = read(path / "manifest.json")
        assert manifest["seed"] == plan["seed"] and manifest["rules_source"] == "lishogi"
        assert manifest["max_ply"] == 4096 and manifest["mode"]["kind"] == "elo"
        assert len(list((path / "pairs").glob("*.json"))) == len(starts)
        values = []
        for i, start in enumerate(starts, 1):
            pair = read(path / "pairs" / f"{i:020}.json")
            assert i == pair["pair_number"] and pair["opening"] == start["prefix"]
            games = pair["games"]
            assert [g["candidate_color"] for g in games] == ["black", "white"]
            points = list(map(score, games))
            assert pair["category"] == (None if None in points else sum(points) * 2)
            lo = mean(0 if p is None else p for p in points)
            hi = mean(1 if p is None else p for p in points)
            values.append((lo, hi))
        data[tag] = values
    return data


def compare(data, contrasts, group, k):
    # All contrasts in one study use the same complete starts.
    complete = [i for i in group if all(a[i][0] == a[i][1] for a in data.values())]
    result = {}
    for key, weights in contrasts.items():
        def value(i, upper):
            return sum(w * data[t][i][upper ^ (w < 0)] for t, w in weights.items())

        def endpoint(v, sign):
            return mean(v) + sign * NormalDist().inv_cdf(1 - 0.025/k) * stdev(v) / len(v)**0.5

        values = [value(i, False) for i in complete]
        bands = [endpoint([value(i, side) for i in group], 2 * side - 1) for side in (0, 1)]
        result[key] = dict(n=len(values), estimate=mean(values), band=bands,
                           interval=[endpoint(values, sign) for sign in (-1, 1)])
    return result


def main(base, path, stage):
    src = runpy.run_path(str(base / "direct-screlu-starting-material/report.py"))
    mp = base / "direct-screlu-groups-in-play"
    plan = src["read"](mp / "policy.json")
    assert __debug__ and sha256(path.read_bytes()).hexdigest() == "de9829f33111b9b2cbc0d3aefaf47f752191ca0c02ccb71c3fb88d9ba390578b"
    starts = src["read"](path)[str(plan["seed"])]
    items = [starts[str(i)] for i in range(1, 201)]
    groups = {"all": list(range(200))}
    for flag, label in enumerate(("kept", "excluded")):
        groups[label] = [i for i, t in enumerate(items) if any(t["categories"]) == flag]
    assert [len(g) for g in groups.values()] == [200, 161, 39]
    if stage == "mp":
        data = rows(plan, plan["new_runs"], items, src)
        factors = runpy.run_path(str(mp / "decompose.py"))["coefficients"]()
        assert len(factors) == 5 and len(data) == 32
        contrasts = {}
        for j, v in enumerate(factors):
            for name, c, g in (("C", 1, 0), ("G", 0, 1), ("C-G", 1, -1)):
                contrasts[name + str(j)] = {
                    t: v[plan["mask"][t]] * {"c": c, "g": g}[plan["labels"][t][0]] for t in data
                }
        k = 15
    elif stage == "ab":
        ab = src["read"](base / "direct-screlu-two-opponents/policy.json")
        assert ab["seed"] == plan["seed"]
        data = rows(ab, ab["reused"] + ab["new_runs"], items, src)
        assert {"".join(ab["labels"][t]) for t in data} == {"cj", "cv", "uj", "uv", "gj", "gv"}
        contrasts = {}
        for label, v in (("H", (1, -1, 0)), ("R", (0, 1, -1)),
                         ("H+R", (1, 0, -1)), ("H-R", (1, -2, 1))):
            contrasts[label] = {t: v["cug".index(ab["labels"][t][0])]/2 for t in data}
        k = 2
    else:
        raise ValueError(stage)
    print(json.dumps({name: compare(data, contrasts, g, k) for name, g in groups.items()},
                     allow_nan=False, indent=2))


if __name__ == "__main__":
    main(Path(sys.argv[1]), Path(sys.argv[2]), sys.argv[3])
