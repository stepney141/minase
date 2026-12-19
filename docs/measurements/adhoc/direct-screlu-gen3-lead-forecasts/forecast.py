"""Compare forecasts at a material lead tied to captures of unpromoted P and I."""

import json
import re
import runpy
import subprocess
import sys
from hashlib import sha256
from pathlib import Path


def read(path):
    return json.loads(path.read_bytes())


def roots(src, base, plan, key):
    game = runpy.run_path(str(src / "compare.py"))
    scan = runpy.run_path(str(src / "front.py"))["scan"]
    api = runpy.run_path(
        str(
            base.parent
            / "nnue-outcome-regression/nnue-outcome-regression-fit/placement_distance.py"
        )
    )
    value = runpy.run_path(
        str(
            base.parents[1] / "audits/gen3-network-against-v2-6-0-2026-12-06/analyze.py"
        )
    )["value"]
    check = runpy.run_path(
        str(base / "direct-screlu-integrated-vs-v360-nodes20000/depths.py")
    )["check"]
    point = runpy.run_path(str(base / "direct-screlu-combined-vs-v350-stc/fixed.py"))[
        "point"
    ]
    tags = [t["run"] for t in plan["assignments"][key]]
    if key == "g":
        assert tags == ["gxg1", "gxg1"]
        tags = ["gxg1"]
    else:
        assert len(tags) == 2 and len(set(tags)) == 2
    folders = {k: plan["folders"][k] for k in tags}
    results = game["collect"]({**plan, "folders": folders}, check, point)
    starts, jobs = [], []
    for i, rows in enumerate(zip(*(results[k] for k in tags), strict=True), 1):
        if any(None in row for row in rows):
            continue
        starts.append(i)
        for tag, scores in zip(tags, rows, strict=True):
            player, rival = plan["labels"][tag]
            assert rival == "c" and player != "c" and (player == "g") == (key == "g")
            path = Path("data/matches", folders[tag], "pairs", f"{i:020}.json")
            pair = read(path)
            opening = pair["opening"]["moves"]
            for j, result in enumerate(scores):
                turns = pair["games"][j]["turns"]
                moves = opening + [t["response"]["usi"] for t in turns]
                first, _ = scan(api, value, moves, len(opening), [1500])
                if 1500 not in first:
                    continue
                color, ply, margin, credit = first[1500]
                if color != j or margin - credit >= 1500:
                    continue
                assert ply % 2 == j and len(opening) < ply < len(moves)
                assert turns[ply - len(opening)]["side"] == ("black", "white")[j]
                row = {
                    "pair": i,
                    "tag": tag,
                    "side": j,
                    "ply": ply,
                    "lead": margin,
                    "credit": credit,
                    "player": player,
                    "result": result,
                    "played": moves[ply],
                }
                jobs.append((row, moves[:ply]))
    return starts, jobs


def scalar(unit, s):
    if unit == "mate":
        assert re.fullmatch(r"[+-]?\d+", s) and s != "0"
        return -30000 if s.startswith("-") else 30000
    assert unit == "cp" and abs(int(s)) < 30000
    return int(s)


def probe(api, proc, moves, budget, label):
    api["send"](
        proc, "usinewgame", "position startpos moves " + " ".join(moves), "eval"
    )
    lines = api["read"](proc, "info string end")
    structure = "Direct" if label == "c" else "LayerStack"
    assert f"info string structure {structure}" in lines
    (static,) = [
        int(x.split()[-1]) for x in lines if x.startswith("info string evaluation ")
    ]
    assert abs(static) <= 28999
    reply = api["query"](proc, moves, f"nodes {budget}")
    last = reply["depths"][-1]
    depth, unit, score, count, pv = last
    assert depth > 0 and 0 < count <= budget and pv.split()[0] == reply["best"]
    return {
        "static": static,
        "search": scalar(unit, score),
        "depth": depth,
        "nodes": count,
        "best": reply["best"],
    }


def forecast(base, src, nets, key):
    protocol = read(Path(__file__).with_name("forecast.json"))
    folder = base / "direct-screlu-gen3-reference" if key == "g" else src
    plan = read(folder / "combined.json")
    assert plan["hash_mb"] == protocol["hash_mb"] == 256
    assert plan["nodes"] == protocol["nodes"] == 20000
    assert plan["threads"] == 1 and plan["rules"] == "lishogi" and not plan["ponder"]
    exe = Path("target/match-cache", plan["commit"], "minase")
    assert sha256(exe.read_bytes()).hexdigest() == plan["binary"]
    api = runpy.run_path(str(base / "direct-screlu-resignation/replay.py"))
    starts, jobs = roots(src, base, plan, key)
    for label in ["g", "c", *sorted({r["player"] for r, _ in jobs} - {"g"})]:
        net = nets / (plan["converted_sha256"][label] + ".bin")
        print(key, label, len(jobs), file=sys.stderr, flush=True)
        with subprocess.Popen(
            [exe, "--protocol", "usi"],
            stdin=subprocess.PIPE,
            stdout=subprocess.PIPE,
            text=True,
        ) as proc:
            try:
                api["setup"](proc, net, 99999, protocol["hash_mb"])
                for row, moves in jobs:
                    if label in ("g", "c", row["player"]):
                        field = label if label in ("g", "c") else "self"
                        row[field] = probe(api, proc, moves, protocol["nodes"], label)
            finally:
                if proc.poll() is None:
                    api["send"](proc, "quit")
                if proc.wait(timeout=20):
                    raise RuntimeError(proc.returncode)
    return {"case": key, "openings": starts, "records": [row for row, _ in jobs]}


if __name__ == "__main__":
    assert __debug__ and len(sys.argv) == 5 and sys.argv[4] in ("fastc", "slowc", "g")
    print(
        json.dumps(
            forecast(*map(Path, sys.argv[1:4]), sys.argv[4]), separators=(",", ":")
        )
    )
