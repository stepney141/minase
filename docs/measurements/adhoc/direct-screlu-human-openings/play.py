"""Replay fixed openings under both assignments of the same two engine builds."""

import json
import runpy
import sys
from contextlib import ExitStack
from hashlib import sha256
from pathlib import Path


def inputs(dest):
    spec = json.loads(Path(__file__).with_name("design.json").read_bytes())
    starts = (dest / "starts.json").read_bytes()
    assert (
        sha256(starts).hexdigest()
        == "c8cb32c5ea62bb3ce2c855f8fbca90687fd3353e15b09cc54e075efeb3875879"
    )
    rows = json.loads(starts)
    assert len(rows) == spec["pairs"] + 1 == 201 and not rows[0]["moves"]
    assert all(r["side"] == 0 for r in rows)
    return spec, rows


def settings(spec, network):
    meta = json.loads(Path("data/matches", spec["reference"], "manifest.json").read_bytes())
    assert spec["rules"] == ",".join(meta["canonical_rules"]) and spec["hash"] == 32
    engines = []
    for role, root in (("candidate", Path("data/direct-screlu-evaluation")), ("baseline", network)):
        e = spec["engines"][role]
        source = meta[role]
        assert source["identity"]["hash"] == e["commit"] and source["identity"]["args"] == []
        exe = Path("target/match-cache", e["commit"], "minase")
        file = root / (e["net"] + ".bin")
        assert sha256(exe.read_bytes()).hexdigest() == e["sha256"] == source["identity"]["sha256"]
        assert sha256(file.read_bytes()).hexdigest() == e["net"] == source["network_sha256"]
        engines.append((e, exe, str(file)))
    return engines


def run(dest, base, network, limit, low, high):
    spec, rows = inputs(dest)
    assert limit in spec["budgets"] and 0 <= low < high <= len(rows)
    api = runpy.run_path(str(base / "direct-screlu-resignation/replay.py"))
    engine = runpy.run_path(str(base / "direct-screlu-vertical-exchange/choose.py"))["engine"]
    play = runpy.run_path(str(base / "direct-screlu-opening-files/continue.py"))["play"]
    cfg = settings(spec, network)
    games = dest / str(limit)
    games.mkdir(exist_ok=True)
    for i in range(low, high):
        row = rows[i]
        for side in (0, 1) if i % 2 == 1 else (1, 0):
            key = dict(index=i, side=side, nodes=limit, prefix=row["moves"])
            path = games / f"{i:03}-{side}.json"
            if path.exists():
                prior = json.loads(path.read_bytes())
                assert all(prior[k] == v for k, v in key.items()) and prior["moves"]
                continue
            with ExitStack() as stack:
                players = [
                    stack.enter_context(engine(api, cfg[p ^ side], spec["rules"])) for p in (0, 1)
                ]
                result = play(api, players, row["moves"], [], limit, spec["rules"])
            assert result["moves"]
            with path.open("x") as out:
                json.dump({**key, **result}, out, separators=(",", ":"))
        print(i, flush=True)


if __name__ == "__main__":
    run(*map(Path, sys.argv[1:4]), *map(int, sys.argv[4:]))
