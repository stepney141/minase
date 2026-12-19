"""Summarize paired counts. Read only closed files with exactly the prescribed runs."""
import json
import math
from pathlib import Path
from statistics import mean, stdev
import sys


def load(path, networks, runs, expected):
    rows = [json.loads(s) for s in path.read_text().splitlines()]
    if len(rows) != 8 * runs:
        raise ValueError((path, len(rows)))
    data = {}
    for r in range(runs):
        for j, net in enumerate(networks):
            for k, case in enumerate(["bench", "replay"]):
                versions = ["reference", "packed"]
                if (r + j + k) % 2:
                    versions.reverse()
                for build in versions:
                    row = rows.pop(0)
                    key = net, case
                    if (row["net"], row["task"], row["round"], row["variant"]) != (*key, r + 1, build):
                        raise ValueError(row)
                    if row["digest"] != expected.setdefault(key, row["digest"]):
                        raise ValueError(("search output", key))
                    fields = {"instructions", "branch-misses"} if runs == 1 else {
                        "cycles", "instructions", "br_misp_retired.cond"}
                    if case == "bench" and runs > 1:
                        fields.add("search_seconds")
                    if (set(row["counts"]) != fields
                            or any(not 0 < v < math.inf for v in row["counts"].values())):
                        raise ValueError(row)
                    data.setdefault((net, case, build), []).append(row["counts"])
    return data


def summarize(reference, trial):
    for metric in reference[0]:
        a = [s[metric] for s in reference]
        b = [s[metric] for s in trial]
        logs = [math.log(x / y) for x, y in zip(a, b, strict=True)]
        point = mean(logs)
        result = dict(reference=mean(a), packed=mean(b), ratio=math.exp(point))
        if len(logs) == 10:
            width = 2.26215716285 * stdev(logs) / math.sqrt(10)
            result.update(interval=[math.exp(point - width), math.exp(point + width)],
                          bounds=[[min(x), max(x)] for x in (a, b)])
        yield metric, result


if __name__ == "__main__":
    root, mode = Path(sys.argv[1]), sys.argv[2]
    networks = json.loads((root / "policy.json").read_text())["networks"]
    digests = {}
    table = load(root / "check.jsonl", networks, 1, digests)
    if mode == "measure":
        table = load(root / "measure.jsonl", networks, 10, digests)
    elif mode != "check":
        raise ValueError(mode)
    for (net, case), digest in digests.items():
        ref, trial = [table[net, case, key] for key in ("reference", "packed")]
        res = dict(summarize(ref, trial))
        print(json.dumps(dict(net=net, case=case, digest=digest, counts=res), allow_nan=False))
