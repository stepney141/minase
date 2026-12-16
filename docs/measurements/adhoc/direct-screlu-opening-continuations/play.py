"""Replay both first moves on every opening where 20k and 200k chose different moves."""

import json
import runpy
import sys
from contextlib import ExitStack
from hashlib import sha256
from pathlib import Path

HERE = Path(__file__).resolve().parent


def data(source, design, key):
    raw = (source / (key + ".jsonl")).read_bytes()
    assert sha256(raw).hexdigest() == design["sources"][key]
    cases = []
    for i, line in enumerate(raw.splitlines(), 1):
        n, opening, _, offsets, history = json.loads(line)
        assert i == n and offsets[-1] == len(history)
        low = history[offsets[0] - 1][1]
        high = history[-1][1]
        if low != high:
            cases.append((n, opening, low, high))
    assert i == 200 and len(cases) == design["positions"][key]
    return cases


def config(folder, design):
    exe = Path("target/match-cache", design["engine"], "minase")
    assert sha256(exe.read_bytes()).hexdigest() == design["sha256"]
    assert (
        design["threads"] == 1 and design["hash_mb"] == 32 and design["limit"] == 4096
    )
    cfg = {}
    for key, digest in design["networks"].items():
        net = folder / (digest + ".bin")
        assert sha256(net.read_bytes()).hexdigest() == digest
        cfg[key] = ({"net": digest}, exe, str(net))
    return cfg


def main(base, source, nets, dest, tag, low, high):
    design = json.loads((HERE / "design.json").read_bytes())
    cfg = config(nets, design)
    api = runpy.run_path(str(base / "direct-screlu-resignation/replay.py"))
    engine = runpy.run_path(str(base / "direct-screlu-vertical-exchange/choose.py"))[
        "engine"
    ]
    play = runpy.run_path(str(base / "direct-screlu-opening-files/continue.py"))["play"]
    assert tag in design["order"]
    root, own, other = tag
    cases = data(source, design, root)
    assert 0 <= low < high <= len(cases)
    for i in range(low, high):
        n, opening, short, long = cases[i]
        spec = (own, other) if len(opening) % 2 == 0 else (other, own)
        order = [("short", short), ("long", long)]
        if i % 2:
            order.reverse()
        for branch, mv in order:
            path = dest / f"{tag}-{n:03d}-{branch}.json"
            assert not path.exists()
            with ExitStack() as stack:
                players = [
                    stack.enter_context(engine(api, cfg[k], design["rules"]))
                    for k in spec
                ]
                result = play(
                    api, players, opening, [mv], design["nodes"], design["rules"]
                )
            assert result["moves"][0] == mv
            with path.open("x") as out:
                json.dump(
                    {
                        "n": n,
                        "tag": tag,
                        "branch": branch,
                        "opening": opening,
                        **result,
                    },
                    out,
                    separators=(",", ":"),
                )
            print(tag, i, n, branch, len(result["moves"]), result["status"], flush=True)


if __name__ == "__main__":
    _, base, source, nets, dest, tag, low, high = sys.argv
    main(Path(base), Path(source), Path(nets), Path(dest), tag, int(low), int(high))
