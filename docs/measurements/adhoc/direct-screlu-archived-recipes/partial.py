"""Reproduce an interrupted first search iteration and measure the required nodes."""

import json
import runpy
import subprocess
import sys
from hashlib import sha256
from pathlib import Path

api = runpy.run_path(sys.argv[1])
archive = Path(sys.argv[2])
plan = json.loads((archive / "combined.json").read_text())
d = Path("data/matches") / plan["folders"]["rug"]
manifest = json.loads((d / "manifest.json").read_text())
pair = json.loads((d / "pairs" / f"{81:020d}.json").read_text())
g = pair["games"][1]
opening = pair["opening"]["moves"]
assert len(opening) == 10 and g["candidate_color"] == "white"
turns = g["turns"]
side = manifest["baseline"]
net = archive / (plan["converted_sha256"]["g"] + ".bin")
engine = Path("target/match-cache") / side["identity"]["hash"] / "minase"
assert sha256(engine.read_bytes()).hexdigest() == side["identity"]["sha256"]
assert net.stem == side["network_sha256"]
assert side["limit"] == {"kind": "fixed", "nodes": 20000, "depth": None}
assert [j + 11 for j, t in enumerate(turns) if t["evaluation"] is None] == [251, 261]


def examine(through, nodes, replay, executable, weights):
    moves = opening.copy()
    with subprocess.Popen(
        [str(executable), "--protocol", "usi"],
        stdin=subprocess.PIPE,
        stdout=subprocess.PIPE,
        text=True,
    ) as p:
        try:
            api["setup"](p, weights, 99999)
            for j, t in enumerate(turns):
                k = j + 11
                u = t["response"]["usi"]
                assert ((k % 2) == 1) == (t["side"] == "black")
                if k == through or (replay and k % 2):
                    limit = nodes if k == through else 20000
                    api["send"](
                        p,
                        "position startpos moves " + " ".join(moves),
                        "moves",
                        f"go nodes {limit}",
                    )
                    legal, *lines = api["read"](p, "bestmove ")
                    assert legal.startswith("moves ")
                    v = lines[-1].split()[1]
                    assert v in legal.split()[1:]
                    rows = [line.split() for line in lines if line.startswith("info depth ")]
                    assert "info string stop nodes" in lines
                    if limit == 20000 and replay:
                        assert v == u, (k, lines[-2:], t)
                        if t["evaluation"] is None:
                            assert v == legal.split()[1] and not rows, (k, legal[:50], lines[-2:])
                        else:
                            assert int(rows[-1][2]) == t["evaluation"]["depth"]
                    if k == through:
                        return dict(
                            ply=k,
                            history=replay,
                            limit=nodes,
                            legal=len(legal.split()) - 1,
                            first=legal.split()[1],
                            best=v,
                            depths=[
                                dict(depth=int(r[2]), nodes=int(r[7]), move=r[13]) for r in rows
                            ],
                            output=lines if not rows else [],
                        )
                moves.append(u)
            raise ValueError(through)
        finally:
            if p.poll() is None:
                api["send"](p, "quit")
            assert p.wait(timeout=20) == 0


def run():
    updated = Path("target/match-cache") / plan["sensitivity"]["commit"] / "minase"
    assert (
        sha256(updated.read_bytes()).hexdigest()
        == "ec9183f1bffe0bfc872e97caa071c3b171fd58c3be8916cdc26ea649f56e9c5d"
    )
    for ply in (251, 261):
        for budget in (20000, 80000):
            yield dict(search="original", role="g", **examine(ply, budget, True, engine, net))
            for search, executable in (("original", engine), ("updated", updated)):
                for name in ("g", "c"):
                    weights = archive / (plan["converted_sha256"][name] + ".bin")
                    yield dict(
                        search=search, role=name, **examine(ply, budget, False, executable, weights)
                    )


if __name__ == "__main__":
    for record in run():
        print(json.dumps(record), flush=True)
