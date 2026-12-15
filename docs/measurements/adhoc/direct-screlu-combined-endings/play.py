"""Replay the positions with a verified mate using the two engines in the match."""

import json
import runpy
import subprocess
import sys
from collections import defaultdict
from hashlib import sha256
from pathlib import Path


def play(src, mate, folder, kind, spec, cases):
    base = src / "direct-screlu-checking-wins"
    if kind == "lishogi":
        module = src / "direct-screlu-resignation/replay.py"
        solver = base / "verify.py"
    else:
        assert kind == "JCSA"
        module = mate / "jcsa/replay.py"
        solver = mate / "jcsa/verify.py"
    api = runpy.run_path(str(module))
    solve = runpy.run_path(str(solver))["solve"]
    outcomes = runpy.run_path(str(base / "choices.py"))["outcomes"]
    programs = {}
    for role in ("candidate", "baseline"):
        side = spec[role]
        ident = side["identity"]
        assert ident["kind"] == "commit"
        engine = Path("target/match-cache", ident["hash"], "minase")
        assert sha256(engine.read_bytes()).hexdigest() == ident["sha256"]
        ((key, path),) = side["options"]
        net = Path(path)
        assert key == "EvalFile" and net.stem == side["network_sha256"]
        programs[role] = engine, net
    engine, net = programs["candidate"]
    for case in cases:
        run, k, j, i = case["key"]
        assert folder.name == run
        pair = json.loads((Path("data/matches", run, "pairs") / f"{k:020}.json").read_bytes())
        game = pair["games"][j - 1]
        moves = [t["response"]["usi"] for t in game["turns"]]
        actor = game["turns"][i - 1]["side"]
        assert (actor == game["candidate_color"]) == (case["role"] == "candidate")
        assert actor != game["termination"].get("winner") and moves[i - 1] == case["actual"]
        history = pair["opening"]["moves"] + moves[: i - 1]
        choices = defaultdict(list)
        choices[case["actual"]].append("played")
        for role, (exe, weights) in programs.items():
            for limit in (20000, 80000, 400000, 2000000):
                (row,) = api["search"](exe, weights, [(history, f"nodes {limit}")], 99999)
                choices[row["best"]].append(role + str(limit))
        with subprocess.Popen(
            [engine, "--protocol", "usi"], text=True, stdin=subprocess.PIPE, stdout=subprocess.PIPE
        ) as p:
            try:
                api["setup"](p, net, 99999, 64)
                proof = solve(p, api, history, "shortest", 8000000)
                assert proof["status"] == "mate"
                for move, labels in choices.items():
                    check = outcomes(api, solve, p, history, move, actor, 1000000)
                    record = dict(key=case["key"], move=move, labels=labels, **check)
                    if "played" in labels:
                        record["shortest"] = proof
                        if "defenses" in check:
                            reply = moves[i]
                            assert reply in check["defenses"]
                            record["reply"] = reply
                            if check["defenses"][reply]["status"] == "unknown":
                                record["again"] = solve(
                                    p, api, history + [move, reply], "any", 8000000
                                )
                    print(json.dumps(record, separators=(",", ":")), flush=True)
            finally:
                if p.poll() is None:
                    api["send"](p, "quit")
                if p.wait(timeout=20):
                    raise RuntimeError(p.returncode)


if __name__ == "__main__":
    src, mate, folder = map(Path, sys.argv[1:])
    report = json.loads((folder / "summary.json").read_bytes())
    cfg = json.loads((Path("data/matches", folder.name) / "manifest.json").read_bytes())
    play(src, mate, folder, cfg["rules_source"], cfg, report["cases"])
