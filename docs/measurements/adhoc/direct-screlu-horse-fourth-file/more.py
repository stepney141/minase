"""Recheck the two selected opportunities and inspect the omitted destinations."""

import json
import runpy
import statistics
import sys
from hashlib import sha256
from pathlib import Path

step = sys.argv[1]
dest, source, module, notation, mob = map(Path, sys.argv[2:])
here = Path(__file__).parent
plan = json.loads((here / "extra.json").read_bytes())
spec = json.loads((here / "design.json").read_bytes())
earlier = runpy.run_path(str(here / "earlier.py"))
raw = (dest / "alternatives.jsonl").read_bytes()
assert sha256(raw).hexdigest() == plan["input"]
records = [json.loads(t) for t in raw.splitlines()]
assert [r["hand"] for r in records] == list(range(22, 134, 2))
items = records[:-1]
chosen = {int(k): v for k, v in plan["chosen"].items()}
assert {r["hand"]: r["chosen"] for r in items if min(r["delta"]) > 0} == chosen
game = earlier["game"](spec)
api = runpy.run_path(str(module))
roots = runpy.run_path(str(source / "roots.py"))
cfg = roots["config"](source)
assert cfg[0]["source"][0] == spec["match"] and cfg[0]["hash_mb"] == 32


def evaluate(p, r):
    n = r["hand"]
    past = game[: n - 1]
    played = r["actual"]
    assert game[n - 1] == played
    if n == 132:
        value = earlier["score"](p, api, past, spec, 320000)
        assert value == r["parent"]
        full = r["choices"]
    else:
        full = list(r["small"])
    out = dict(hand=n, actual=played)
    if n in chosen or n == 132:
        out["parent"] = earlier["score"](p, api, past, spec, 8000000)
        out["deep"] = {m: earlier["score"](p, api, past + [m], spec, 8000000) for m in full}
        assert all(x["unit"] == "cp" for x in out["deep"].values())
    if n != 132:
        pair = r["large"]
        for m in full:
            if m not in pair:
                pair[m] = earlier["score"](p, api, past + [m], spec, 2000000)
        assert set(pair) == set(full) and all(x["unit"] == "cp" for x in pair.values())
        best = min((m for m in pair if m != played), key=lambda m: (pair[m]["score"], m))
        out.update(scores=pair, best=best, delta=pair[played]["score"] - pair[best]["score"])
    return out


def counts(deltas):
    return dict(
        positive=sum(x > 0 for x in deltas),
        tied=deltas.count(0),
        negative=sum(x < 0 for x in deltas),
        median=statistics.median(deltas),
    )


def summary():
    all_moves = [json.loads(t) for t in (dest / "examined.jsonl").open()]
    assert len(all_moves) == 56 and sorted(r["hand"] for r in all_moves) == list(range(22, 134, 2))
    data = {r["hand"]: r for r in all_moves}
    attempts = sum(len(r["scores"]) - 1 for r in data.values() if r["hand"] != 132)
    assert attempts == 161
    rows = []
    for r in items:
        u = data[r["hand"]]
        pair = r["delta"]
        assert r["actual"] == u["actual"] and set(u["scores"]) == set(r["small"])
        assert pair[1] <= u["delta"]
        rows.append([u["hand"], r["chosen"], pair[0], pair[1], u["best"], u["delta"]])
    print(
        json.dumps(
            dict(
                attempts=attempts,
                small=counts([v[2] for v in rows]),
                chosen=counts([v[3] for v in rows]),
                best=counts([v[5] for v in rows]),
                changed=sum(r[1] != r[4] for r in rows),
                rows=rows,
                extra={
                    k: {m: v["score"] for m, v in data[k]["deep"].items()} for k in [*chosen, 132]
                },
                root={k: data[k]["parent"] for k in [*chosen, 132]},
            )
        )
    )


if step == "evaluate":
    with roots["player"](api, cfg, False) as p, (dest / "examined.jsonl").open("x") as out:
        for r in sorted(records, key=lambda r: r["hand"] not in chosen and r["hand"] != 132):
            print(json.dumps(evaluate(p, r), separators=(",", ":")), file=out, flush=True)
elif step == "summary":
    summary()
else:
    for hand, move in chosen.items():
        case = dict(spec, target=move, sample=[hand])
        assert move in items[(hand - 22) // 2]["small"] and hand not in spec["sample"]
        if step == "report":
            earlier["verify"](dest, source, game, case, runpy.run_path(str(notation)), mob)
        else:
            play = runpy.run_path(str(source / "continue.py"))["play"]
            earlier["play_games"](dest, api, roots["player"], cfg, game, case, play, int(step))
