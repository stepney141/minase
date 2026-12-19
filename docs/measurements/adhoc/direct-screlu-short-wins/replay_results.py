"""Recheck only the wins and draws for the original defender using the recorded weights."""
import hashlib
import json
from pathlib import Path
import runpy
import sys


def rows(path):
    with path.open() as source:
        for r in source:
            yield json.loads(r)


def key(row):
    return row["run"], row["pair"], row["game"], row["hand"]


def check(d, usi, engine, corrected):
    run = runpy.run_path(str(Path(__file__).with_name("continue.py")))["run"]
    cases = {key(r): r for r in rows(d/"defense.jsonl")}
    before = {(key(r), r["cap"]): r for r in rows(d/"before.jsonl")}
    digest = hashlib.sha256(engine.read_bytes()).hexdigest()
    seen = set()
    for t in rows(d/"continued.jsonl"):
        k = key(t)
        assert t["cold"] == before[k,t["nodes"]]["decision"]
        seen.add((k, t["nodes"]))
        if t["status"] == "ongoing" or t["status"].startswith("win "+t["winner"]+" "):
            continue
        assert t["status"].startswith(("draw ", "win "))
        root = Path("data/matches", t["run"])
        pair = json.loads((root/"pairs"/f'{t["pair"]:020d}.json').read_bytes())
        manifest = json.loads((root/"manifest.json").read_bytes())
        candidate = pair["games"][t["game"]-1]["candidate_color"]
        nets = {}
        for side in ("black", "white"):
            role = manifest["candidate" if side == candidate else "baseline"]
            assert role["identity"]["sha256"] == digest
            path = Path(dict(role["options"])["EvalFile"])
            assert path.stem == role["network_sha256"]
            nets[side] = path
        case = cases[k]
        assert run(usi, engine, dict.fromkeys(nets, corrected), case, t["alternative"], t["nodes"]) == t
        new = run(usi, engine, nets, case, t["alternative"], t["nodes"])
        print(json.dumps(new, separators=(",", ":")), flush=True)
    assert len(seen) == 2 * sum(bool(c["avoid_six"]) for c in cases.values())


if __name__ == "__main__":
    module, d, engine, corrected = map(Path, sys.argv[1:])
    check(d, runpy.run_path(str(module)), engine, corrected)
