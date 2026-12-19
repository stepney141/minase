"""Reproduce the first recorded search, then change its node budget from an empty history."""

import json
import runpy
import subprocess
import sys
from hashlib import sha256
from pathlib import Path

HERE = Path(__file__).resolve().parent


def read(path):
    return json.loads(path.read_bytes())


def record(pair, color, role):
    [g] = [g for g in pair["games"] if int(g["candidate_color"] != color) == role]
    t = g["turns"][0]
    assert t["side"] == color
    e = t["evaluation"]
    score = e["score"]
    if score["kind"] == "cp":
        unit, value = "cp", score["value"]
    else:
        assert score["kind"] in ("mate_in", "mated_in") and score["moves"] is not None
        unit, value = "mate", score["moves"] * (1 if score["kind"] == "mate_in" else -1)
    return [t["response"]["usi"], e["depth"], unit, value]


def roots(meta, study, key):
    timed, fixed, role = meta["pairings"][key]
    for n in range(1, study["pairs"] + 1):
        filename = f"{n:020d}.json"
        clock, nodes = [
            read(Path("data/matches", study["folders"][tag], "pairs", filename))
            for tag in (timed, fixed)
        ]
        assert clock["pair_number"] == nodes["pair_number"] == n
        assert clock["opening"] == nodes["opening"]
        moves = nodes["opening"]["moves"]
        color = ("black", "white")[len(moves) % 2]
        yield n, moves, record(nodes, color, role), record(clock, color, role)


def run(base, nets, dest, keys, end):
    meta = read(HERE / "policy.json")
    study = read(base / "direct-screlu-clock-and-nodes/study.json")
    api = runpy.run_path(str(base / "direct-screlu-resignation/replay.py"))
    exe = Path("target/match-cache", study["commit"], "minase")
    assert sha256(exe.read_bytes()).hexdigest() == meta["executable"]
    assert 0 < end <= study["pairs"] and set(keys) <= set(meta["pairings"])
    for key in keys:
        net = nets / (study["networks"][key] + ".bin")
        with subprocess.Popen(
            [exe, "--protocol", "usi"],
            text=True,
            stdin=subprocess.PIPE,
            stdout=subprocess.PIPE,
        ) as p:
            try:
                api["setup"](p, net, 99999, 256)
                with (dest / (key + ".jsonl")).open("x") as out:
                    for n, moves, recorded, clock in roots(meta, study, key):
                        runs = []
                        for cap in meta["nodes"]:
                            api["send"](p, "usinewgame")
                            trial = api["query"](p, moves, "nodes " + str(cap))
                            depths = [
                                [d, pv.split()[0], u, int(v), nodes]
                                for d, u, v, nodes, pv in trial["depths"]
                            ]
                            d, best, u, v, nodes = depths[-1]
                            assert 1 <= nodes <= cap and best == trial["best"]
                            if runs:
                                prev = runs[-1]
                                assert prev == depths[: len(prev)], (
                                    key,
                                    n,
                                    cap,
                                    prev[-1],
                                    depths[len(prev) - 1],
                                )
                            else:
                                assert [best, d, u, v] == recorded, (
                                    key,
                                    n,
                                    [best, d, u, v],
                                    recorded,
                                )
                            runs.append(depths)
                        print(
                            json.dumps(
                                [n, moves, clock, [len(r) for r in runs], runs[-1]]
                            ),
                            file=out,
                            flush=True,
                        )
                        if n % 25 == 0 or n == end:
                            print(key, n, flush=True)
                        if n == end:
                            break
            finally:
                if p.poll() is None:
                    api["send"](p, "quit")
                if p.wait(timeout=20) != 0:
                    raise RuntimeError(p.returncode)


if __name__ == "__main__":
    _, folder, weights, output, labels, count = sys.argv
    run(Path(folder), Path(weights), Path(output), labels, int(count))
