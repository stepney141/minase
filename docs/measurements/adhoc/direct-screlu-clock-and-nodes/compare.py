"""Contrast time and node limits on identical openings, using the archived match records."""

import json
from collections import Counter
from math import sqrt
from pathlib import Path
from statistics import NormalDist, mean, median, stdev


def read(path):
    return json.loads(path.read_bytes())


def settings(study, runs):
    common = None
    for label, tags in study["comparisons"].items():
        for k, tag in enumerate(tags):
            base = runs[tag]
            settings = read(base / "manifest.json")
            [inv] = read(base / "invocations.json")
            assert inv["runner"] == {
                "version": "3.4.0",
                "sha256": "84647d24cf215c67d4213d7be47c5191b48c8b568d056c7d1cdfd9696cc8effb",
            }
            assert (
                inv["target_pairs"]
                == study["pairs"]
                == len(list((base / "pairs").glob("*.json")))
            )
            assert settings.pop("concurrency") == study["concurrency"][tag]
            assert settings["seed"] == study["seed"] and settings["max_ply"] == 4096
            assert (
                settings["rules_source"] == "lishogi"
                and not settings["ponder"]
                and settings["mode"] == {"kind": "elo"}
            )
            for role, code in zip(("candidate", "baseline"), label, strict=True):
                spec = settings[role]
                assert (
                    settings["hash_mb"][role] == 256
                    and settings["engine_threads"][role] == 1
                )
                assert spec["identity"]["hash"] == study["commit"]
                assert (
                    spec["identity"]["sha256"]
                    == "7c96519496e3dcb0e87c269a28eed76d7557aac361a9f237085c9eae6373f24d"
                )
                limit = spec.pop("limit")
                if k:
                    assert limit == {"kind": "fixed", "nodes": 20000, "depth": None}
                else:
                    assert limit == {
                        "kind": "time",
                        "base_ms": 10000,
                        "increment_ms": 100,
                        "byoyomi_ms": 0,
                    }
                [(opt, path)] = spec.pop("options")
                net = study["networks"][code]
                assert opt == "EvalFile" and Path(path).name == net + ".bin"
                assert spec.pop("network_sha256") == net
            if common is None:
                common = settings
            assert settings == common


def result(g, opening):
    t = g["termination"]
    if t["kind"] == "cutoff":
        assert len(g["turns"]) + len(opening["moves"]) == 4096
        return None
    if t["kind"] == "adjudicated_draw":
        return 0.5
    assert t["kind"] == "adjudicated_win" and t["winner"] in ("black", "white")
    return int(t["winner"] == g["candidate_color"])


def contrast(coef, rows, count):
    delta = []
    plus = minus = 0.0
    values = []
    for pairs in rows:
        detail = [(weight / 2, x) for tag, weight in coef.items() for x in pairs[tag]]
        value = sum(w * x for w, x in detail if x is not None)
        plus += value + sum(w for w, x in detail if x is None and w > 0)
        minus += value + sum(w for w, x in detail if x is None and w < 0)
        if all(x is not None for w, x in detail):
            delta.append(value)
            values.append([mean(pairs[tag]) for tag in coef])
    n = len(delta)
    s = stdev(delta) / sqrt(n)
    m = mean(delta)

    def ci(k):
        r = NormalDist().inv_cdf(1 - 0.025 / k) * s
        return [m - r, m + r]

    return {
        "pairs": n,
        "terms": coef,
        "rates": list(map(mean, zip(*values, strict=True))),
        "change": m,
        "se": s,
        "individual": ci(1),
        "adjusted": ci(count),
        "range_all": [minus / len(rows), plus / len(rows)],
    }


def paired_records(runs, n):
    scores, starts = {}, {}
    first = None
    for tag, base in runs.items():
        pair = read(base / "pairs" / f"{n:020d}.json")
        assert pair["pair_number"] == n
        opening = pair["opening"]
        who = ("black", "white")[len(opening["moves"]) % 2]
        seeds = [(g["candidate_seed"], g["baseline_seed"]) for g in pair["games"]]
        control = (pair["pair_seed"], opening, seeds)
        if first is None:
            first = control
        assert first == control
        scores[tag] = []
        starts[tag] = {}
        for g, color in zip(pair["games"], ("black", "white"), strict=True):
            assert g["candidate_color"] == color
            scores[tag].append(result(g, opening))
            t = g["turns"][0]
            assert t["side"] == who and t["evaluation"]["perspective"] == who
            assert t["response"]["kind"] == "move"
            starts[tag][int(color != who)] = (
                t["response"]["usi"],
                t["evaluation"]["depth"],
                t["think_time_ns"] / 1e6,
            )
        actual = None if None in scores[tag] else int(sum(scores[tag]) * 2)
        assert actual == pair["category"]
    return scores, starts


def outcomes(values):
    valid = [row for row in values if None not in row]
    scores = Counter(x for row in valid for x in row)
    return {
        "pairs": len(valid),
        "wdl": [scores[x] for x in (1, 0.5, 0)],
        "rate": mean(map(mean, valid)),
        "cut": [i for i, row in enumerate(values, 1) if None in row],
    }


def start_summary(first, timed, fixed, side):
    a = [s[timed][side] for s in first]
    b = [s[fixed][side] for s in first]

    def means(entries):
        return {
            "depth": mean(t[1] for t in entries),
            "median_ms": median(t[2] for t in entries),
        }

    return {
        "a": means(a),
        "b": means(b),
        "deeper": sum(x[1] > y[1] for x, y in zip(a, b, strict=True)),
        "changed": sum(x[0] != y[0] for x, y in zip(a, b, strict=True)),
    }


def moves(first, tags):
    answers = {}
    for name, (timed, fixed) in tags.items():
        for side, network in enumerate(name):
            a = [row[timed][side][0] for row in first]
            b = [row[fixed][side][0] for row in first]
            new = [(x, y) for x, y in zip(b, a, strict=True) if x != y]
            key = (timed, str(side))
            answers[".".join(key)] = {
                "network": network,
                "changed": len(new),
                "from": Counter(x for x, y in new).most_common(3),
                "to": Counter(y for x, y in new).most_common(3),
                "modal_transition": Counter(new).most_common(3),
            }
    results = {}
    for label, (x, i, y, j) in {
        "C": ("CG", 0, "CU", 0),
        "G": ("CG", 1, "UG", 1),
        "U": ("UG", 0, "CU", 1),
        "C-U": ("CG", 0, "UG", 0),
        "V-U": ("VG", 0, "UG", 0),
        "C-G": ("CG", 0, "CG", 1),
        "U-G": ("UG", 0, "UG", 1),
    }.items():
        results[label] = [
            sum(row[l][i][0] != row[r][j][0] for row in first)
            for l, r in zip(tags[x], tags[y], strict=True)
        ]
    return {"responses": answers, "different": results}


def main():
    study = read(Path(__file__).with_name("study.json"))
    runs = {
        tag: Path("data/matches") / folder for tag, folder in study["folders"].items()
    }
    settings(study, runs)
    rows, first = zip(
        *(paired_records(runs, n) for n in range(1, study["pairs"] + 1)), strict=True
    )
    contrasts = {}
    for name in study["contrasts"]:
        terms = {}
        for j, label in enumerate(name.split("-")):
            timed, fixed = study["comparisons"][label]
            terms[timed] = (-1) ** j
            terms[fixed] = -terms[timed]
        contrasts[name] = contrast(terms, rows, len(study["contrasts"]))
    starts = {
        key: [start_summary(first, tags[0], tags[1], side) for side in (0, 1)]
        for key, tags in study["comparisons"].items()
        if len(tags) == 2
    }
    [tag] = study["comparisons"]["GG"]
    control = sum(s[tag][0][0] != s[tag][1][0] for s in first)
    out = {
        "runs": {tag: outcomes([row[tag] for row in rows]) for tag in runs},
        "contrasts": contrasts,
        "starts": starts,
        "moves": moves(
            first, {k: v for k, v in study["comparisons"].items() if len(v) == 2}
        ),
        "repeated_gg_changed": control,
    }
    print(json.dumps(out, indent=2, allow_nan=False))


if __name__ == "__main__":
    main()
