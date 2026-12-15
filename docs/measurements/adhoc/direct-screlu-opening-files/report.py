"""Check both full games and compare scores and piece activity by position."""

import json
import runpy
import subprocess
import sys
from collections import Counter
from pathlib import Path

import numpy as np


def collection(folder):
    entry = runpy.run_path(str(folder / "roots.py"))
    positions = entry["cases"](folder)
    sample = json.loads((folder / "selected.json").read_bytes())["records"]
    assert len(sample) == len({tuple(s["key"][:2]) for s in sample})
    for i, row in enumerate(sample):
        p = positions[row["position"]]
        assert row["key"] == p["key"] and p["side"] == len(p["moves"]) % 2
        opened = row["options"]["open"]["opens"]
        assert opened and set(opened) <= set(p["quiet"])
        for label in ("open", "closed"):
            line = json.loads((folder / "played" / f"{i:04d}-{label}.json").read_bytes())
            assert line["index"] == i and line["key"] == p["key"] and line["label"] == label
            assert line["moves"][0] == row["options"][label]["move"]
            assert entry["opens"](p, line["moves"][0]) == (opened if label == "open" else [])
            yield dict(
                position=row["position"],
                group=row["group"],
                label=label,
                side=p["side"],
                opened=opened,
                moves=p["moves"] + line["moves"],
                status=line["status"],
                key=p["key"],
            )


def totals(folder, mob, api, cases):
    data = "".join(
        json.dumps({"rules": "L1,L2,P0,P3,R1,E1,E3", **x}, separators=(",", ":")) + "\n"
        for x in cases
    )
    score = subprocess.check_output([folder / "target/release/referee"], input=data, text=True)
    assert list(map(int, score.split())) == [len(cases), sum(len(x["moves"]) for x in cases)]
    activity = runpy.run_path(str(mob / "mobility.py"))
    inputs = []
    for case in cases:
        for limit in (41 + case["side"], 100):
            prefix = case["moves"][:limit]
            first = activity["observe"](api, prefix)[case["side"]]
            inputs.append(dict(moves=prefix, first=first, side=case["side"]))
    payload = "".join(json.dumps(row, separators=(",", ":")) + "\n" for row in inputs)
    *entries, check = subprocess.check_output(
        [mob / "target/release/mobility", "L1,L2,P0,P3,R1,E1,E3"], text=True, input=payload
    ).splitlines()
    assert int(check.split()[0]) == len(inputs) == len(entries) == len(cases) * 2

    def piece_counts(i):
        return {k + str(f): stats for _, k, f, *stats in json.loads(entries[i])}

    for i, case in enumerate(cases):
        p = 2 * i
        pre, post = piece_counts(p), piece_counts(p + 1)
        records = []
        for name in case["opened"]:
            a, b = pre[name], post[name]
            assert a[0] == a[1] == 11 and a[4] == a[5] == 0
            piece = inputs[p + 1]["first"][name]
            moved = piece["moved"] is not None
            lost = piece["taken"] is not None
            records.append(
                dict(
                    moved=moved,
                    captured_first=lost and not moved,
                    missing=lost,
                    unguarded=b[4] > a[4],
                    target=b[5] > a[5],
                    support=b[2] > a[2],
                    option=b[0] - b[1] > 0,
                )
            )
        any_piece = {k: int(any(row[k] for row in records)) for k in records[0]}
        status = case["status"]
        cutoff = status == "ongoing"
        if cutoff or status.startswith("draw "):
            value = 0.5
        else:
            value = float(status.split()[1] == ["black", "white"][case["side"]])
        yield dict(
            key=case["key"],
            group=case["group"],
            opened=case["opened"],
            label=case["label"],
            plies=len(case["moves"]),
            status=status,
            score=value,
            cutoff=int(cutoff),
            **any_piece,
        )


def summary(matches):
    assert matches and len(matches) % 2 == 0
    left, right = matches[::2], matches[1::2]
    assert all(
        left_row["key"] == r["key"] and left_row["label"] == "open" and r["label"] == "closed"
        for left_row, r in zip(left, right, strict=True)
    )
    n = len(left)
    rng = np.random.default_rng(1)
    w = np.stack([np.bincount(rng.integers(n, size=n), minlength=n) for _ in range(10000)])
    output = dict(n=n, total=sum(r["plies"] for r in matches), contrasts={})
    for field in (
        "score",
        "cutoff",
        "moved",
        "captured_first",
        "missing",
        "unguarded",
        "target",
        "support",
        "option",
    ):
        v = np.array([r[field] for r in matches], dtype=float).reshape(n, 2)
        delta = v[:, 0] - v[:, 1]
        low, high = np.percentile((w @ delta) / n, [2.5, 97.5])
        output["contrasts"][field] = dict(
            totals=v.sum(axis=0).tolist(),
            diff=float(delta.mean()),
            interval=[float(low), float(high)],
        )
        if field == "score":
            c = np.array([r["cutoff"] for r in matches], dtype=float).reshape(n, 2)
            margin = 0.5 * float(c.sum()) / n
            output["sensitivity"] = [float(delta.mean()) + t * margin for t in (-1, 1)]
            favorable = delta + 0.5 * c.sum(axis=1)
            output["rightLimit"] = float(np.percentile((w @ favorable) / n, 97.5))
            output["paired"] = dict(Counter(f"{a:g}/{b:g}" for a, b in v))
            output["status"] = [
                dict(Counter(r["status"] for r in group)) for group in (left, right)
            ]
            output["split"] = dict(Counter(s["key"][0] for s in left))
            output["pieces"] = dict(
                Counter("".join(sorted(k[0] for k in r["opened"])) for r in left)
            )
    return output


if __name__ == "__main__":
    folder, mob, module = map(Path, sys.argv[1:4])
    cases = list(collection(folder))
    items = list(totals(folder, mob, runpy.run_path(str(module)), cases))
    results = {}
    for group in ("primary", "secondary"):
        data = [row for row in items if row["group"] == group]
        if data:
            results[group] = summary(data)
    with (folder / "items.json").open("x") as f:
        json.dump(items, f, indent=2)
    with (folder / "report.json").open("x") as f:
        json.dump(results, f, allow_nan=False, indent=2)
