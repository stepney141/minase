"""Compare the two SPSA targets and the corrected weights on identical starts."""

import json
import runpy
import sys
from math import sqrt
from pathlib import Path
from statistics import NormalDist, mean, stdev


def settings(policy, tag):
    folder, _ = policy["trials"][tag]
    trial = dict(policy)
    data = Path("data/matches", folder)
    m = json.loads((data / "manifest.json").read_bytes())
    [inv] = json.loads((data / "invocations.json").read_bytes())
    if inv["runner"]["sha256"] != policy["runner_sha256"]:
        raise ValueError(folder)
    for role, key in zip(("candidate", "baseline"), policy["labels"][tag], strict=True):
        player = policy["engines"][key]
        identity = m[role]["identity"]
        if (identity["kind"] != "commit" or identity["sha256"] != player["binary"]
                or [k for k, v in m[role]["options"]] != ["EvalFile"]):
            raise ValueError((role, folder))
        trial[role] = player["commit"]
        trial[role + "_net"] = player["net"]
    return trial


def sample(pair, index, point):
    games = pair["games"]
    if pair["pair_number"] != index or [g["candidate_color"] for g in games] != ["black", "white"]:
        raise ValueError(index)
    identity = (pair["pair_seed"], pair["opening"],
                [(g["candidate_seed"], g["baseline_seed"]) for g in games])
    scores = [point(g) for g in games]
    complete = None not in scores
    low = sum(s for s in scores if s is not None)
    high = low + 2 * scores.count(None)
    if pair["category"] != (low if complete else None):
        raise ValueError((index, scores))
    return identity, (low / 4, high / 4)


def collect(policy, check, point):
    fingerprints = {}
    observations = {}
    for tag in policy["trials"]:
        data = check(settings(policy, tag), tag)
        values = []
        for i in range(1, policy["pairs"] + 1):
            path = data / "pairs" / f"{i:020d}.json"
            fingerprint, bounds = sample(json.loads(path.read_bytes()), i, point)
            if fingerprints.setdefault(i, fingerprint) != fingerprint:
                raise ValueError((tag, i))
            values.append(bounds)
        observations[tag] = values
    return observations


def contrasts(scores):
    [n] = set(map(len, scores.values()))
    common = [i for i in range(n) if all(v[i][0] == v[i][1] for v in scores.values())]
    if len(common) < 2:
        raise ValueError("fewer than two complete pairs")
    z = NormalDist().inv_cdf(1 - 0.05 / 12)
    results = {}

    def summarize(label, bounds):
        sample = [bounds[i][0] for i in common]
        avg = mean(sample)
        half = z * stdev(sample) / sqrt(len(common))
        results[label] = dict(rate=avg, interval=[avg - half, avg + half],
                              bounds=[mean(v) for v in zip(*bounds, strict=True)])

    for name in ("tcv", "tvg"):
        a, b = scores[name + "2"], scores[name + "8"]
        summarize(name + "2", a)
        summarize(name + "8", b)
        summarize(name, [(s - y, t - x) for (x, y), (s, t) in zip(a, b, strict=True)])
    known = {tag: mean(scores[tag][i][0] for i in common) for tag in ("d57", "d58")}
    return dict(complete=[i + 1 for i in common], z=z, results=results, reference=known)


if __name__ == "__main__":
    script, adhoc, *tags = sys.argv
    policy = json.loads(Path(script).with_name("study.json").read_bytes())
    tools = runpy.run_path(str(Path(adhoc) / "direct-screlu-integrated-vs-v360-nodes20000" / "depths.py"))
    if tags:
        [tag] = tags
        result = tools["describe"](settings(policy, tag), tag)["counts"]
    else:
        fixed = runpy.run_path(str(Path(adhoc) / "direct-screlu-combined-vs-v350-stc" / "fixed.py"))
        result = contrasts(collect(policy, tools["check"], fixed["point"]))
    print(json.dumps(result, allow_nan=False, indent=2))
