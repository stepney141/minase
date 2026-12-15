"""Query the engine at a prespecified list of positions from two earlier matches."""

import json
import re
import runpy
import subprocess
import sys
from contextlib import contextmanager
from hashlib import sha256
from pathlib import Path


def config(folder):
    design = json.loads((folder / "design.json").read_bytes())
    assert sha256((folder / "positions.jsonl").read_bytes()).hexdigest() == design["digest"]
    a, b = [
        json.loads(Path("data/matches", name, "manifest.json").read_bytes())
        for name in design["source"]
    ]
    assert a["canonical_rules"] == b["canonical_rules"] == "L1 L2 P0 P3 R1 E1 E3".split()
    spec = a["candidate"]
    for key in ("identity", "options", "network_sha256"):
        assert spec[key] == b["candidate"][key]
    meta = spec["identity"]
    assert meta["kind"] == "commit" and meta["hash"] == design["subject"] and meta["args"] == []
    exe = Path("target/match-cache", meta["hash"], "minase")
    assert sha256(exe.read_bytes()).hexdigest() == meta["sha256"]
    ((key, path),) = spec["options"]
    net = Path(path)
    assert key == "EvalFile" and net.stem == spec["network_sha256"]
    return design, exe, net


@contextmanager
def player(api, config, pv):
    design, exe, net = config
    with subprocess.Popen(
        [exe, "--protocol", "usi"], text=True, stdin=subprocess.PIPE, stdout=subprocess.PIPE
    ) as p:
        try:
            api["setup"](p, net, 99999, design["hash_mb"])
            if pv:
                api["send"](p, "setoption name MultiPV value " + str(design["multipv"]), "isready")
                api["read"](p, "readyok")
            yield p
        finally:
            if p.poll() is None:
                api["send"](p, "quit")
            if p.wait(timeout=20):
                raise RuntimeError(p.returncode)


def opens(case, move):
    src, dest, *more = re.findall(r"[0-9]+[a-l]", move)
    affected = [k for k in case["quiet"] if src in case["targets"][k]]
    if affected:
        assert not more and src != dest
    return affected


def analyze(api, p, design, case):
    limit = design["root_nodes"]
    api["send"](
        p,
        "usinewgame",
        "position startpos moves " + " ".join(case["moves"]),
        "state",
        "moves",
        "go nodes " + str(limit),
    )
    state, legal, *lines = api["read"](p, "bestmove ")
    assert state.startswith("state rules L1,L2,P0,P3,R1,E1,E3 board ")
    assert state.endswith((" b" if case["side"] == 0 else " w") + " status ongoing")
    assert legal.startswith("moves ")
    moves = legal.split()[1:]
    assert len(set(moves)) == len(moves)
    width = min(design["multipv"], len(moves))
    depth = 0
    top = []
    for line in lines:
        if not line.startswith("info depth "):
            continue
        m = re.fullmatch(
            r"info depth (\d+) multipv (\d+) score (cp|mate) ([+-]?\d+) nodes (\d+) nps \d+ time \d+ pv (.*)",
            line,
        )
        if not m:
            raise ValueError(line)
        step, rank, unit, score, nodes, pv = m.groups()
        if int(step) > depth:
            assert (not depth or len(top) == width) and int(step) == depth + 1
            top = []
            depth += 1
        assert int(step) == depth and int(rank) == 1 + len(top)
        move = pv.split()[0]
        assert move in moves and int(nodes) <= limit
        top.append(
            dict(move=move, unit=unit, score=int(score), nodes=int(nodes), opens=opens(case, move))
        )
    assert len(top) == width and width == len(set(a["move"] for a in top))
    assert lines[-1].split()[1] == top[0]["move"]
    return dict(
        key=case["key"],
        legal=len(moves),
        options=sum(bool(opens(case, m)) for m in moves),
        depth=depth,
        top=top,
    )


def cases(folder):
    return [r for r in map(json.loads, (folder / "positions.jsonl").open()) if r["quiet"]]


def run(folder, module):
    api = runpy.run_path(str(module))
    cfg = config(folder)
    order = cases(folder)
    assert len(order) == cfg[0]["roots"] and order[0]["key"] == [cfg[0]["source"][1], 147, 1]
    dest = folder / "scores"
    dest.mkdir(exist_ok=True)
    for i, case in enumerate(order):
        name = dest / f"{i:04d}.json"
        if name.is_file():
            assert json.loads(name.read_bytes())["key"] == case["key"]
            continue
        with player(api, cfg, True) as p:
            out = analyze(api, p, cfg[0], case)
        with name.open("x") as s:
            print(json.dumps(out, separators=(",", ":")), file=s)
        if i % 100 == 0:
            print(i, case["key"], flush=True)


if __name__ == "__main__":
    run(Path(sys.argv[1]), sys.argv[2])
