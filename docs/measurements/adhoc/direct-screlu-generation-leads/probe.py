"""Record the first full search and static evaluation on every material-lead board."""

import json
import re
import runpy
import sys
from pathlib import Path


def evaluate(api, p, r, label, limit):
    position = "position startpos moves " + " ".join(r["moves"])
    api["send"](p, position, "state", f"go nodes {limit}")
    state, *rows, move = api["read"](p, "bestmove ")
    assert state.startswith("state rules " + r["rules"] + " board ")
    assert state.endswith((" b" if r["side"] == 0 else " w") + " status ongoing")
    best = move.split()[1]
    assert best not in ("resign", "none", "win")
    depths = [s.split() for s in rows if s.startswith("info depth ")]
    partial = "info string partial" in rows
    if depths:
        last = depths[-1]
        assert last[:4] == ["info", "depth", str(len(depths)), "score"]
        assert partial == (last[6] == "lowerbound")
        assert re.fullmatch(r"[+-]?\d+", last[5])
        assert (
            0 < int(last[last.index("nodes") + 1]) <= limit and last[last.index("pv") + 1] == best
        )
        if partial:
            depths.pop()
    else:
        assert rows == ["info string stop nodes"]
    score = None
    if depths:
        final = depths[-1]
        assert final[:4] == ["info", "depth", str(len(depths)), "score"]
        assert final[4] in ("mate", "cp") and final[6] == "nodes"
        assert re.fullmatch(r"[+-]?\d+", final[5]) and 0 < int(final[7]) <= limit
        score = final[4:6]
    api["send"](p, position, "state", "moves", "eval")
    same, legal, *values, end = api["read"](p, "info string end")
    assert state == same and legal.startswith("moves ") and best in legal.split()[1:]
    assert end == "info string end"
    columns = ["evaluation"] + (
        ["psqt", "dense", "fv-scale"] if label in "gj" else ["linear", "nonlinear"]
    )
    evaluation = {}
    for col in columns:
        (value,) = [s.split()[-1] for s in values if s.startswith("info string " + col + " ")]
        evaluation[col] = int(value)
    static = evaluation["evaluation"]
    if label in "gj":
        scale = evaluation["fv-scale"]
        assert scale > 0
        raw = int((evaluation["psqt"] + evaluation["dense"]) / scale)
    else:
        raw = evaluation["linear"] + evaluation["nonlinear"]
    assert static == min(28999, max(-28999, raw))
    return {
        "best": best,
        "depth": len(depths),
        "search": score,
        "partial": partial,
        "static": static,
    }


def measure(d, study, previous, trade, tools, replay):
    lib = runpy.run_path(str(d / "replay.py"))
    api = runpy.run_path(str(replay))
    engine = runpy.run_path(str(trade / "choose.py"))["engine"]
    for group in ("g15", "c15"):
        protocol, plan, shared, source, cases = lib["inputs"](d, study, previous, group)
        configs = lib["choices"](plan, shared, source, d.parent)
        labels = protocol["sets"][group]["labels"]
        assert labels == list("gcjv")
        for i, r in enumerate(cases):
            row = {"group": group, "index": i, "key": r["key"]}
            for label in labels:
                with engine(api, configs[label], r["rules"]) as p:
                    row[label] = evaluate(api, p, r, label, protocol["nodes"])
            print(json.dumps(row, separators=(",", ":")), flush=True)


if __name__ == "__main__":
    measure(*map(Path, sys.argv[1:]))
