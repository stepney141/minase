"""Prepare paired continuations, retaining only the random prefixes from the second match."""

from hashlib import sha256
import json
from pathlib import Path
import runpy
import shutil
import subprocess
import sys

HERE = Path(__file__).resolve().parent


def read(p):
    return json.loads(p.read_bytes())


def openings(config):
    folder = Path("data/matches") / config["name"]
    spec = read(folder / "manifest.json")
    assert spec["seed"] == config["seed"] and spec["rules_source"] == "lishogi"
    for n in range(1, config["n"] + 1):
        p = read(folder / "pairs" / f"{n:020d}.json")
        assert p["pair_number"] == n
        moves = p["opening"]["moves"]
        assert 8 <= len(moves) <= 12
        yield n, p["pair_seed"], p["opening"]["seed"], moves


def measure(base, plan, nets, cases, out):
    exe = Path("target/match-cache", plan["engine"], "minase")
    assert sha256(exe.read_bytes()).hexdigest() == plan["sha256"]
    api = runpy.run_path(str(base / "direct-screlu-resignation/replay.py"))
    with subprocess.Popen(
        [exe, "--protocol", "usi"], text=True, stdin=subprocess.PIPE, stdout=subprocess.PIPE
    ) as p:
        try:
            api["setup"](p, nets / (plan["networks"]["C"] + ".bin"), 99999, plan["root_hash_mb"])
            with out.open("x") as f:
                for n, _, _, moves in cases:
                    logs = []
                    for cap in plan["root_nodes"]:
                        api["send"](p, "usinewgame")
                        q = api["query"](p, moves, "nodes " + str(cap))
                        hist = [
                            [d, pv.split()[0], u, int(score), nodes]
                            for d, u, score, nodes, pv in q["depths"]
                        ]
                        assert 0 < hist[-1][-1] <= cap and hist[-1][1] == q["best"]
                        if logs:
                            assert logs[0] == hist[: len(logs[0])]
                        logs.append(hist)
                    print(json.dumps([n, moves, None, list(map(len, logs)), logs[-1]]), file=f)
        finally:
            if p.poll() is None:
                api["send"](p, "quit")
            if p.wait(timeout=20):
                raise RuntimeError(p.returncode)


def setup(base, src, nets, old, work):
    plan = read(HERE / "design.json")
    seeds = set()
    groups = set()
    histories = set()
    for name, config in plan["inputs"].items():
        cases = list(openings(config))
        for _, p, s, moves in cases:
            assert p not in seeds and s not in groups and tuple(moves) not in histories
            seeds.add(p)
            groups.add(s)
            histories.add(tuple(moves))
        out = work / name
        out.mkdir()
        log = out / "C.jsonl"
        if name == "original":
            assert sha256((old / "C.jsonl").read_bytes()).hexdigest() == config["trace_sha256"]
            shutil.copyfile(old / "C.jsonl", log)
        else:
            assert name == "fresh"
            measure(base, plan, nets, cases, log)
        changed = 0
        for (n, _, _, moves), line in zip(cases, log.read_bytes().splitlines(), strict=True):
            i, prefix, _, levels, hist = json.loads(line)
            assert n == i and prefix == moves and levels[-1] == len(hist)
            changed += int(hist[levels[0] - 1][1] != hist[-1][1])
        assert 0 < changed <= len(cases)
        if name == "original":
            assert changed == 100
        print(name, len(cases), changed)
        for tag, (sample, budget) in plan["conditions"].items():
            if sample != name:
                continue
            folder = work / tag
            folder.mkdir()
            for script in ("play.py", "analyze.py"):
                shutil.copyfile(src / script, folder / script)
            spec = {
                k: plan[k]
                for k in ("engine", "sha256", "threads", "hash_mb", "limit", "rules", "networks")
            }
            spec.update(
                nodes=budget,
                positions={"C": changed},
                order=["CCG"],
                sources={"C": sha256(log.read_bytes()).hexdigest()},
            )
            with (folder / "design.json").open("x") as f:
                json.dump(spec, f, indent=2)
            if tag != "O20":
                (folder / "evidence").mkdir()


if __name__ == "__main__":
    setup(*map(Path, sys.argv[1:]))
