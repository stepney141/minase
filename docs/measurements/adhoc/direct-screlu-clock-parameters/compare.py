"""Compare 17 clock settings head to head, keeping all other parameters identical."""

import json
import runpy
import sys
from hashlib import sha256
from math import sqrt
from pathlib import Path
from statistics import NormalDist, mean, stdev


def read(path):
    return json.loads(path.read_bytes())


def settings(root, tuner, plan):
    groups = runpy.run_path(str(root / "direct-screlu-groups-in-play/settings.py"))
    collect = runpy.run_path(str(root / "direct-screlu-search-activation/activation.py"))
    old, now = collect["old"], collect["current"]
    assert sha256(tuner.read_bytes()).hexdigest() == plan["tuning"]
    assert groups["declared"](tuner) == now
    search = groups["options"](groups["settings"](root)[0], 15)
    time = [
        ["Tune_" + k, str(v[0])]
        for k, v in old.items()
        if k not in collect["search_keys"] and v != now[k]
    ]
    both = {"Tune_" + k: str(v[0]) for k, v in old.items() if v != now[k]}
    assert len(search) == 83 and len(time) == 17 and dict(search + time) == both
    return search, time


def verify(plan, tag, tuner, search, time, manifest, invocations):
    net, mask = plan["conditions"][tag]
    [call] = invocations
    assert call["runner"] == {"version": plan["runner"], "sha256": plan["runner_sha256"]}
    assert call["target_pairs"] == plan["openings"] == 200
    assert call["cpu"]["logical_cores"] == 17 and plan["cpus"] == "0-16"
    m = manifest
    assert m["mode"] == {"kind": "elo"} and m["concurrency"] == plan["concurrency"] == 10
    assert m["rules_source"] == plan["rules"] == "lishogi"
    assert m["canonical_rules"] == ["L1", "L2", "P0", "P3", "R1", "E1", "E3"]
    assert m["seed"] == plan["seed"] and m["max_ply"] == plan["max_ply"] == 4096
    assert m["ponder"] is plan["ponder"] is False
    assert m["candidate"]["identity"] == m["baseline"]["identity"]
    shared = {0: [], 15: search}[mask]
    for role, extra in [("candidate", time), ("baseline", [])]:
        spec = m[role]
        ident = spec["identity"]
        assert ident["kind"] == "command" and Path(ident["program"]).name == tuner.name
        assert ident["args"] == ["--protocol", "usi"] and ident["protocol"] == "usi"
        assert spec["network_sha256"] == plan["converted_sha256"][net]
        (key, path), *options = spec["options"]
        assert key == "EvalFile" and Path(path).name == spec["network_sha256"] + ".bin"
        assert options == shared + extra
        assert m["engine_threads"][role] == plan["threads"] == 1
        assert m["hash_mb"][role] == plan["hash_mb"] == 256
        assert spec["limit"] == dict(
            kind="time", **{k: plan[k] for k in ("base_ms", "increment_ms", "byoyomi_ms")}
        )


def collect(plan, root, tuner):
    search, time = settings(root, tuner, plan)
    point = runpy.run_path(str(root / "direct-screlu-combined-vs-v350-stc/fixed.py"))["point"]
    openings, scores = {}, {}
    for tag in plan["order"]:
        folder = Path("data/matches", plan["folders"][tag])
        verify(
            plan, tag, tuner, search, time,
            read(folder / "manifest.json"), read(folder / "invocations.json"),
        )
        pairs = folder / "pairs"
        assert len(list(pairs.glob("*.json"))) == plan["openings"]
        row = []
        for i in range(1, plan["openings"] + 1):
            pair = read(pairs / f"{i:020d}.json")
            games = pair["games"]
            signature = (
                pair["pair_seed"], pair["opening"],
                [(g["candidate_seed"], g["baseline_seed"]) for g in games],
            )
            assert pair["pair_number"] == i and openings.setdefault(i, signature) == signature
            assert [g["candidate_color"] for g in games] == ["black", "white"]
            values = [point(g) for g in games]
            known = sum(v for v in values if v is not None)
            caps = values.count(None)
            assert pair["category"] == (None if caps else known)
            row.append((known / 4, (known + caps * 2) / 4))
        scores[tuple(plan["conditions"][tag])] = row
    return scores


def compare(scores):
    a, b, c, d = [scores[k] for k in (("c", 15), ("c", 0), ("g", 15), ("g", 0))]
    rows = list(zip(a, b, c, d, strict=True))
    common = [i for i, row in enumerate(rows) if all(lo == hi for lo, hi in row)]
    if len(common) < 2:
        raise ValueError("too few common openings")
    contrasts = {
        "C15": (1, 0, 0, 0),
        "C0": (0, 1, 0, 0),
        "G15": (0, 0, 1, 0),
        "G0": (0, 0, 0, 1),
        "C15-C0": (1, -1, 0, 0),
        "G15-G0": (0, 0, 1, -1),
        "C15-G15": (1, 0, -1, 0),
        "C0-G0": (0, 1, 0, -1),
        "C15-C0-G15+G0": (1, -1, -1, 1),
    }
    z = NormalDist().inv_cdf(1 - 0.025 / len(contrasts))
    results = {}
    for name, weights in contrasts.items():
        bounds = []
        for row in rows:
            terms = [
                sorted((w * (low - 0.5), w * (high - 0.5)))
                for w, (low, high) in zip(weights, row, strict=True)
            ]
            bounds.append([sum(t) for t in zip(*terms, strict=True)])
        values = [bounds[i][0] for i in common]
        avg = mean(values)
        half = z * stdev(values) / sqrt(len(common))
        results[name] = {
            "estimate": avg,
            "interval": [avg - half, avg + half],
            "bounds": [mean(t) for t in zip(*bounds, strict=True)],
        }
    return {"common": [i + 1 for i in common], "z": z, "contrasts": results}


if __name__ == "__main__":
    if not __debug__:
        raise ValueError("assertions must be enabled")
    script, directory, binary = map(Path, sys.argv)
    policy = read(script.with_name("policy.json"))
    print(json.dumps(compare(collect(policy, directory, binary)), indent=2, allow_nan=False))
