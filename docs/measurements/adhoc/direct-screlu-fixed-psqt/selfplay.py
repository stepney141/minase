"""Compare the size of a fixed change on held positions from previously measured matches."""

import json
import runpy
import sys
from collections import defaultdict
from hashlib import sha256
from pathlib import Path
from statistics import mean, pstdev


def read(path, digest):
    text = path.read_bytes()
    assert sha256(text).hexdigest() == digest
    return [json.loads(line) for line in text.splitlines()]


def scores(d, source, out, choose, usi):
    old = source / "static-adjustment"
    series = read(
        old / "targets.jsonl",
        "28bac4d02eb0791560c22bf281693a7ed21a025342d8b96780a3d8970310967a",
    )
    original = read(
        old / "scores.jsonl",
        "cb349ad8eebc6d0d5fc979d40623161600b750a4444be6fec6b40afb9311321d",
    )
    assert len(original) == len(series) == 5921
    plan = json.loads((d / "combined.json").read_bytes())
    code = runpy.run_path(str(old / "measure.py"))
    engine = runpy.run_path(str(choose))["engine"]
    api = runpy.run_path(str(usi))
    (rules,) = {t["rules"] for t in series}
    for key, (parent, _, _) in plan["doses"].items():
        cfg = code["net_config"](out, plan, key, plan["converted_sha256"][key])
        with engine(api, cfg, rules) as player:
            for case, ref in zip(series, original, strict=True):
                state, parts = code["evaluate"](api, player, case, parent)
                assert case["key"] == ref["key"] and state == ref["state"]
                values = ref["values"]
                assert key not in values
                if parent == "u":
                    assert parts["nonlinear"] == values["u"]["nonlinear"]
                else:
                    assert all(
                        parts[k] == values[parent][k] for k in ("dense", "fv-scale")
                    )
                values[key] = parts
    groups = defaultdict(list)
    for row, ref in zip(series, original, strict=True):
        name, _, _, mark = row["key"]
        r = {k: v["evaluation"] for k, v in ref["values"].items()}
        assert max(map(abs, r.values())) < 28999
        r["size"] = row["size"]
        groups[name + "-" + mark].append(r)
    assert len(groups) == 17
    return groups


def distribution(group):
    result = dict(n=len(group), pieces=mean(r["size"] for r in group))
    change = {
        k: [r[k] - r[source] for r in group]
        for k, source in (("c", "u"), ("uf", "u"), ("gf", "g"), ("jf", "j"))
    }
    for k, values in change.items():
        source = "u" if k == "c" else k[0]
        baseline = [r[source] for r in group]
        result[k] = dict(
            mean=mean(values),
            absolute=mean(map(abs, values)),
            std=pstdev(values),
            original_std=pstdev(baseline),
            relative_std=pstdev(values) / pstdev(baseline),
        )
    for a, b in (("gf", "jf"), ("uf", "c")):
        result[a + "-" + b] = mean(
            abs(x - y) for x, y in zip(change[a], change[b], strict=True)
        )
    return result


if __name__ == "__main__":
    assert __debug__
    samples = scores(*map(Path, sys.argv[1:]))
    print(json.dumps({k: distribution(v) for k, v in samples.items()}, allow_nan=False))
