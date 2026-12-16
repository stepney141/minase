"""Contrast the original capture with a reply chosen independently by the improved engine."""

import json
import runpy
import sys
from contextlib import ExitStack
from pathlib import Path


def options(row):
    mv = row["actual"]
    return {"historical": [mv, row["capture"]], "preferred": [mv, row["deep"][mv][4][0]]}


def load(folder, source):
    choose = runpy.run_path(str(folder / "choose.py"))
    play = runpy.run_path(str(folder / "play.py"))
    cfg, cases = play["read"](folder, source, choose)
    assert sum(options(r)["preferred"] == options(r)["historical"] for r in cases) == 7
    return choose, cfg, cases


def run(folder, source, tools, module):
    choose, cfg, cases = load(folder, source)
    play = runpy.run_path(str(tools / "continue.py"))["play"]
    app = runpy.run_path(str(module))
    out = folder / "forced"
    out.mkdir(exist_ok=True)
    for i, row in enumerate(cases):
        moves = options(row)
        for label in ("historical", "preferred") if i % 2 == 0 else ("preferred", "historical"):
            if label == "preferred" and moves[label] == moves["historical"]:
                continue
            path = out / f"{i:04d}-{label}.json"
            if path.is_file():
                saved = json.loads(path.read_bytes())
                assert saved["label"] == label and saved["key"] == row["key"]
                assert saved["moves"][:2] == moves[label] and saved["nodes"] == 20000
                continue
            with ExitStack() as stack:
                players = [
                    stack.enter_context(choose["engine"](app, cfg, row["rules"])) for _ in range(2)
                ]
                result = play(app, players, row["moves"], moves[label], 20000, row["rules"])
            with path.open("x") as f:
                json.dump(
                    {"key": row["key"], "label": label, "nodes": 20000, **result},
                    f,
                    separators=(",", ":"),
                )
        print(i, flush=True)


def report(folder, source, tools):
    _, _, cases = load(folder, source)
    out = folder / "forced"
    assert len(list(out.glob("*.json"))) == 227
    stats = runpy.run_path(str(folder / "paired.py"))
    records = []
    lines = []
    for i, r in enumerate(cases):
        moves = options(r)
        one = {"cluster": r["cluster"], "key": r["key"]}
        for label, prefix in moves.items():
            if label == "preferred" and prefix == moves["historical"]:
                one["preferred"] = one["historical"]
                continue
            entry, line = stats["load"](out, i, r, label, r["side"], 20000)
            assert entry["moves"][:2] == prefix
            one[label] = entry
            lines.append(line)
        safe, line = stats["load"](folder / "20000", i, r, "safe", r["side"], 20000)
        assert safe["moves"][0] == r["safe"]
        one["safe"] = safe
        lines.append(line)
        records.append(one)
    stats["verify"](lines, tools / "target/release/referee")
    print(
        json.dumps(
            {
                other: stats["pairs"](records, "historical", other)
                for other in ("preferred", "safe")
            },
            allow_nan=False,
        )
    )


if __name__ == "__main__":
    {"play": run, "report": report}[sys.argv[1]](*map(Path, sys.argv[2:]))
