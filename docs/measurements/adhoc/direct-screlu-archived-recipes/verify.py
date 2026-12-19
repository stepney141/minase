"""Pair archived networks on unchanged openings and cross-check material leads."""

import json
import runpy
import sys
from collections import Counter
from pathlib import Path
from statistics import mean


def check_settings(trend, plan, jobs, tag, reference, run):
    ref = plan["existing"]
    settings = trend["settings"]
    if tag not in plan["sensitivity"]["different_search"]:
        assert settings(plan, jobs, ref, reference) == settings(plan, jobs, tag, run)
        return

    read = trend["load"]
    control = settings(plan, jobs, ref, reference)
    changed = read(run / "manifest.json")
    [old] = read(reference / "invocations.json")
    [new] = read(run / "invocations.json")
    assert new["runner"] == old["runner"] and new["target_pairs"] == plan["openings"]
    assert changed.pop("concurrency") == jobs[tag][0]
    for role, label in zip(trend["ROLES"], plan["labels"][tag], strict=True):
        spec = changed[role]
        net = plan["converted_sha256"][label]
        [(option, path)] = spec.pop("options")
        assert option == "EvalFile" and Path(path).name == net + ".bin"
        assert spec.pop("network_sha256") == net
        actual, expected = spec["identity"], control[role]["identity"]
        assert actual.pop("hash") == plan["sensitivity"]["commit"]
        assert actual.pop("sha256") == plan["sensitivity"]["binary"]
        expected.pop("hash")
        expected.pop("sha256")
    assert changed == control


def verify(trend, plan, jobs, tag):
    read = trend["load"]
    ref = plan["existing"]
    ref_dir, run = [Path("data/matches", plan["folders"][k]) for k in [ref, tag]]
    check_settings(trend, plan, jobs, tag, ref_dir, run)
    scores, effort, endings = [], [Counter(), Counter()], Counter()
    for n in range(1, plan["openings"] + 1):
        rel = f"pairs/{n:020d}.json"
        game_pair, original = read(run / rel), read(ref_dir / rel)
        assert game_pair["pair_number"] == n == original["pair_number"]
        for key in ("pair_seed", "opening"):
            assert game_pair[key] == original[key]
        for g, r, color in zip(
            game_pair["games"], original["games"], ("black", "white"), strict=True
        ):
            assert g["candidate_color"] == color == r["candidate_color"]
            for key in ("candidate_seed", "baseline_seed"):
                assert g[key] == r[key]
            for t in g["turns"]:
                e = effort[int(t["side"] != color)]
                if t["stop_reason"] == "depth":
                    assert t["evaluation"]["depth"] == 256
                    assert t["evaluation"]["bound"] == "exact"
                    assert t["completed_time_ms"] is not None
                    e["depth_cap"] += 1
                else:
                    assert t["stop_reason"] == "nodes"
                e["moves"] += 1
                if t["evaluation"] is None:
                    assert t["completed_time_ms"] is None
                    e["no_depth"] += 1
                else:
                    e["sum_depth"] += t["evaluation"]["depth"]
            term = g["termination"]
            endings[term["kind"]] += 1
        c = game_pair["category"]
        scores.append(None if c is None else c / 4)
    return dict(
        rate=mean(x for x in scores if x is not None), scores=scores, endings=endings, effort=effort
    )


def main(d, trend, tags):
    plan, jobs = trend["load"](d / "combined.json"), trend["load"](d / "allocation.json")["jobs"]
    if tags:
        for t in tags:
            stats = verify(trend, plan, jobs, t)
            with (d / t / "checked.json").open("x") as f:
                json.dump(stats, f, allow_nan=False, indent=2)
            print(t, stats["rate"], stats["endings"])
    else:
        runs = {k: trend["load"](d / k / "checked.json")["scores"] for k in jobs}
        out = {}
        for pair in plan["comparisons"]:
            i, j = pair.split("-")
            if i in runs and j in runs:
                out[pair] = trend["comparison"](runs[i], runs[j])
        print(json.dumps(out, allow_nan=False, indent=2))


if __name__ == "__main__":
    main(Path(sys.argv[1]), runpy.run_path(sys.argv[2]), sys.argv[3:])
