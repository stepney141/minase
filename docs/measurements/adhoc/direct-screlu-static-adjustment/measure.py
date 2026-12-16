"""Evaluate the same move history with each frozen network using the USI protocol."""

import json
import runpy
import sys
from hashlib import sha256
from pathlib import Path


def net_config(base, plan, label, digest):
    binary = Path("target/match-cache", plan["commit"], "minase")
    entry = json.loads(
        Path("data/matches", plan["folders"]["gc3"], "manifest.json").read_bytes()
    )
    engine = entry["candidate"]["identity"]
    assert engine["hash"] == plan["commit"] and not engine["args"]
    assert sha256(binary.read_bytes()).hexdigest() == engine["sha256"]
    folder = (
        Path("data/direct-screlu-evaluation") if label in ("two", "other") else base
    )
    path = folder / (digest + ".bin")
    assert sha256(path.read_bytes()).hexdigest() == digest
    return {"net": digest}, binary, str(path)


def evaluate(api, p, row, label):
    moves = row["moves"]
    assert len(moves) % 2 == row["side"]
    api["send"](p, "position startpos moves " + " ".join(moves), "state", "eval")
    state, *values, end = api["read"](p, "info string end")
    assert state.startswith("state rules " + row["rules"] + " board ")
    assert state.endswith((" b" if row["side"] == 0 else " w") + " status ongoing")
    assert end == "info string end"
    stack = label in ("g", "j")
    columns = ("psqt", "dense", "fv-scale") if stack else ("linear", "nonlinear")
    fields = {}
    for col in ("evaluation", *columns):
        (value,) = [
            s.split()[-1] for s in values if s.startswith("info string " + col + " ")
        ]
        fields[col] = int(value)
    if stack:
        assert fields["fv-scale"] > 0
        raw = int((fields["psqt"] + fields["dense"]) / fields["fv-scale"])
    else:
        raw = fields["linear"] + fields["nonlinear"]
    assert fields["evaluation"] == max(-28999, min(28999, raw))
    return state, fields


def measure(base, targets, api_file, engine_file):
    plan = json.loads((base / "combined.json").read_bytes())
    policy = json.loads((base / "static-adjustment/study.json").read_bytes())
    assert (
        sha256((base / "combined.json").read_bytes()).hexdigest() == policy["archive"]
    )
    api = runpy.run_path(str(api_file))
    engine = runpy.run_path(str(engine_file))["engine"]
    (rules,) = {row["rules"] for row in targets}
    records = [{"key": row["key"], "values": {}} for row in targets]
    for label, digest in policy["weights"].items():
        cfg = net_config(base, plan, label, digest)
        with engine(api, cfg, rules) as p:
            for row, item in zip(targets, records, strict=True):
                state, fields = evaluate(api, p, row, label)
                assert state == item.setdefault("state", state)
                item["values"][label] = fields
    for record in records:
        print(json.dumps(record, separators=(",", ":")))


if __name__ == "__main__":
    root, path, replay, choose = map(Path, sys.argv[1:])
    measure(root, list(map(json.loads, path.read_bytes().splitlines())), replay, choose)
