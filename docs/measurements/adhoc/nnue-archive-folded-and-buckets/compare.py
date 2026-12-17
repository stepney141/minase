"""Recount paired games for two archived changes to LayerStack."""

import hashlib
import json
import sys
from collections import Counter
from math import log10, sqrt
from pathlib import Path
from statistics import NormalDist, mean, stdev

HERE = Path(__file__).resolve().parent
MATCHES = Path("data/matches")


def read(name):
    return json.loads(name.read_bytes())


P = read(HERE / "policy.json")
ROLES = ["candidate", "baseline"]


def training(spec):
    settings = []
    for role in ROLES:
        entity = spec[role]
        folder = Path(entity["training"])
        cfg = read(folder / "config.json")
        args = cfg["arguments"]
        files = cfg["inputs"]["files"]
        assert len(files) == 43 and args["seed"] == 2026120701
        assert list(map(Path, [f["path"] for f in files])) == [
            Path(p).resolve() for p in args["data"]
        ]
        summary = read(folder / "summary.json")
        assert summary["completed_steps"] == 25496 and summary["selected_superbatch"] == 8
        net = (folder / "nnue.bin").read_bytes()
        assert hashlib.sha256(net).hexdigest() == entity["network"]
        assert (
            b"PSQT=4,"
            if role == "candidate" and spec["kind"] == "Four output buckets"
            else b"PSQT=1,"
        ) in net[:256]
        settings.append(
            (
                cfg["inputs"],
                cfg["preprocessing"],
                cfg["settings"],
                {k: v for k, v in args.items() if k not in ("data", "output_dir")},
            )
        )
    assert settings[0] == settings[1]


def manifest(spec, timed, concurrency):
    folder = MATCHES / spec["origin" if timed else "name"]
    game = read(folder / "manifest.json")
    [call] = read(folder / "invocations.json")
    expected = (
        spec["previous_runner"] if timed else {"version": P["runner"], "sha256": P["runner_sha256"]}
    )
    assert call["runner"] == expected and call["target_pairs"] == P["pairs"]
    assert game["format_version"] == 8 and game["mode"] == {"kind": "elo"}
    assert game["seed"] == spec["seed"] and game["concurrency"] == concurrency
    assert game["rules_source"] == P["rules"] and game["max_ply"] == P["max_ply"]
    assert game["canonical_rules"] == ["L1", "L2", "P0", "P3", "R1", "E1", "E3"]
    assert not game["ponder"]
    limit = (
        {"kind": "time", "base_ms": 10000, "increment_ms": 100, "byoyomi_ms": 0}
        if timed
        else {"kind": "fixed", "nodes": P["nodes"], "depth": None}
    )
    for role in ROLES:
        assert (
            game["engine_threads"][role] == P["threads"] and game["hash_mb"][role] == P["hash_mb"]
        )
        model = spec[role]
        engine = game[role]
        assert engine["network_sha256"] == model["network"] and engine["limit"] == limit
        [(name, value)] = engine["options"]
        assert name == "EvalFile" and Path(value).name == model["network"] + ".bin"
        binary = engine["identity"]
        assert binary["kind"] == "commit" and not binary["args"]
        assert binary["hash"] == model["commit"] and binary["sha256"] == model["binary"]
    stamp = read(folder / "summary.json")
    assert not stamp["invocation_active"] and not stamp["interrupted"]
    return folder


def score(game):
    end = game["termination"]
    if end["kind"] == "adjudicated_draw":
        return 0.5
    if end["kind"] == "cutoff":
        return None
    assert end["kind"] == "adjudicated_win" and end["winner"] in ("black", "white")
    return int(end["winner"] == game["candidate_color"])


def summarize(folder):
    identifiers, valid, low, high = [], [], [], []
    points, bins = Counter(), Counter()
    effort = [Counter(), Counter()]
    for i in range(1, P["pairs"] + 1):
        pair = read(folder / "pairs" / f"{i:020}.json")
        assert pair["pair_number"] == i
        keys = [pair["pair_seed"], pair["opening"]]
        scores = []
        for g, color in zip(pair["games"], ("black", "white"), strict=True):
            assert g["candidate_color"] == color
            keys.extend([g["candidate_seed"], g["baseline_seed"]])
            scores.append(score(g))
            for turn in g["turns"]:
                x = effort[int(turn["side"] != color)]
                x["turns"] += 1
                if turn["evaluation"] is None:
                    x["missing"] += 1
                else:
                    x["sum_depth"] += turn["evaluation"]["depth"]
                x[turn["stop_reason"]] += 1
        identifiers.append(keys)
        stopped = scores.count(None)
        lower = sum(x for x in scores if x is not None) / 2
        low.append(lower)
        high.append(lower + stopped / 2)
        if stopped:
            assert pair["category"] is None
            valid.append(None)
        else:
            assert pair["category"] == 4 * lower
            points.update(scores)
            bins[int(4 * lower)] += 1
            valid.append(lower)
    complete = [x for x in valid if x is not None]
    n = len(complete)
    avg = mean(complete)
    width = 1.96 * sqrt(sum((x - avg) ** 2 for x in complete)) / n
    elo = [400 * log10(t / (1 - t)) for t in (avg - width, avg, avg + width)]
    return (
        {
            "n": n,
            "score": avg,
            "elo": elo,
            "bounds": [mean(low), mean(high)],
            "effort": effort,
            "wdl": [points[t] for t in (1, 0.5, 0)],
            "bins": [bins[t] for t in range(5)],
        },
        (valid, low, high),
        identifiers,
    )


def contrast(sample, lo, hi):
    assert all(a <= b for a, b in zip(lo, hi, strict=True)) and len(lo) == P["pairs"]
    avg = mean(sample)
    width = 1.96 * stdev(sample) / sqrt(len(sample))
    z = NormalDist().inv_cdf(1 - 0.05 / 8)
    band = [mean(seq) + sign * z * stdev(seq) / sqrt(len(seq)) for seq, sign in ((lo, -1), (hi, 1))]
    return {
        "n": len(sample),
        "mean": avg,
        "interval": [avg - width, avg + width],
        "bounds": [mean(lo), mean(hi)],
        "band": band,
    }


def compare(key, jobs, previous_only):
    spec = P["tests"][key]
    training(spec)
    before, clock, ids = summarize(manifest(spec, True, spec["original_concurrency"]))
    if previous_only:
        return before
    after, node, pairs = summarize(manifest(spec, False, jobs[key][0]))
    assert ids == pairs
    for e in after["effort"]:
        assert e["nodes"] + e["depth"] == e["turns"]
    paired = [
        a - b for a, b in zip(node[0], clock[0], strict=True) if a is not None and b is not None
    ]
    fixed = [[x - 0.5 for x in a if x is not None] for a in node]
    diff = [[u - v for u, v in zip(node[i], clock[3 - i], strict=True)] for i in (1, 2)]
    return {
        "clock": before,
        "nodes": after,
        "fixed": contrast(*fixed),
        "change": contrast(paired, *diff),
    }


if __name__ == "__main__":
    assert __debug__
    jobs = read(HERE / "allocation.json")["jobs"]
    mode = sys.argv[1]
    assert mode in ("clock", "both", *P["new_runs"])
    runs = [mode] if mode in P["new_runs"] else P["new_runs"]
    print(
        json.dumps({k: compare(k, jobs, mode == "clock") for k in runs}, indent=2, allow_nan=False)
    )
