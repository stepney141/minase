"""Match checking and unrestricted short wins to the same games and turns."""

import json
import runpy
import sys
from collections import Counter
from pathlib import Path


def verified(path, label):
    found = {}
    for raw in (path / (label + ".jsonl")).read_bytes().splitlines():
        row = json.loads(raw)
        key = tuple(row[k] for k in ("run", "pair", "game", "hand"))
        assert key not in found
        found[key] = row
    return found


def combined(src, path):
    load = runpy.run_path(str(src / "direct-screlu-move-limit/compare.py"))["load"]
    full = load(path / "checking.jsonl")
    selected = load(path / "deep.jsonl")
    assert selected.keys() <= full.keys()
    assert {k[:2] for k in selected} == {k[:2] for k, v in full.items() if v["unknown"]}
    old = verified(path, "checked")
    deep = verified(path, "confirmed")
    for cases, proofs in ((full, old), (selected, deep)):
        assert set(proofs) == {key + (a["hand"],) for key, r in cases.items() for a in r["found"]}
    full.update(selected)
    old.update(deep)
    return full, old


def main(src, path):
    games, proofs = combined(src, path)
    summary = json.loads((path / "three.json").read_bytes())["overall"]
    counts = Counter()
    cases = []
    for record in (path / "other.jsonl").read_bytes().splitlines():
        data = json.loads(record)
        key = tuple(data[k] for k in ("run", "pair", "game"))
        r = games.pop(key)
        assert key[0] == path.name and r["candidate"] == data["candidate"]
        assert r["result"] == data["result"] and r["turns"] == data["moves"]
        assert r["tested"] == len(data["examined"])
        counts.update(r["unknown"])
        counts.update(games=1, turns=r["tested"], mate=len(r["found"]), nomate=r["no_mate"])
        for role in ("candidate", "baseline"):
            owns = lambda side: (side == r["candidate"]) == (role == "candidate")
            positions = {p["hand"]: p for p in data["examined"] if owns(p["side"])}
            counts[role + "_games"] += bool(positions)
            counts[role + "_turns"] += len(positions)
            checked = [x for x in r["found"] if owns(x["side"])]
            counts[role + "_mates"] += len(checked)
            counts[role + "_with_mate"] += bool(checked)
            for x in checked:
                k = key + (x["hand"],)
                proof = proofs.pop(k)
                assert positions[k[-1]]["side"] == proof["actor"] == x["side"]
                assert proof["proved"]["line"] == x["line"] and proof["actual"] == x["actual"]
                cases.append(dict(key=k, role=role, actual=x["actual"], shortest=proof["shortest"]))
    assert not games and not proofs
    assert all(summary[k] == counts[k] for k in ("games", "turns"))
    assert counts["candidate_turns"] + counts["baseline_turns"] == counts["turns"]
    print(json.dumps(dict(short=summary, checking=counts, cases=cases)))


if __name__ == "__main__":
    main(*map(Path, sys.argv[1:]))
