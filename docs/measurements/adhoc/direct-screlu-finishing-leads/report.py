"""Recheck all conversions and aggregate differences from the original leader's side."""

import json
import runpy
import sys
from pathlib import Path


def run(folder, source, tools, trade, role, limit):
    api = runpy.run_path(str(folder / "play.py"))
    stats = runpy.run_path(str(trade / "paired.py"))
    design = json.loads((folder / "design.json").read_bytes())
    cases = api["records"](design, source, role)
    labels = api["labels"](design, role, limit)
    directory = folder / f"{role}-{limit}"
    assert len(list(directory.glob("*.json"))) == len(cases) * len(labels)
    lines = []
    items = []
    for i, r in enumerate(cases):
        obj = {
            "cluster": r["cluster"],
            "key": r["key"],
            "rules": r["rules"],
            "near": r["near"],
            "enemy": r["enemy"],
        }
        for name in labels:
            values, line = stats["load"](
                directory, i, r, name, ("black", "white")[r["side"]], limit
            )
            assert values["moves"]
            obj[name] = {k: v for k, v in values.items() if k != "moves"}
            lines.append(line)
        items.append(obj)
        if len(lines) >= 200:
            stats["verify"](lines, tools / "target/release/referee")
            lines = []
    if lines:
        stats["verify"](lines, tools / "target/release/referee")
    summary = {}
    for a, b in [
        ("both", "release"),
        ("weights", "release"),
        ("coefficients", "release"),
        ("both", "coefficients"),
        ("both", "weights"),
    ]:
        if a in labels and b in labels:
            summary[a + "-" + b] = stats["pairs"](items, a, b)
    summary["lishogi"] = stats["pairs"](
        [r for r in items if r["rules"] == "L1,L2,P0,P3,R1,E1,E3"], "both", "release"
    )
    summary["JCSA"] = stats["pairs"](
        [r for r in items if r["rules"] == "L0,P0,R1,E0"], "both", "release"
    )
    assert summary["lishogi"]["n"] + summary["JCSA"]["n"] == summary["both-release"]["n"]
    with (folder / f"items-{role}-{limit}.json").open("x") as dst:
        json.dump(items, dst, separators=(",", ":"))
    print(json.dumps(summary, allow_nan=False))


if __name__ == "__main__":
    run(*map(Path, sys.argv[1:5]), *map(int, sys.argv[5:]))
