"""Vary the model in one 60-ply interval and after that interval."""

import json
import runpy
import sys
from contextlib import ExitStack
from pathlib import Path

HERE = Path(__file__).resolve().parent


def read(path):
    return json.loads(path.read_bytes())


def cases(design):
    src = design["input"]
    d = Path("data/matches") / src["name"]
    spec = read(d / "manifest.json")
    assert spec["seed"] == src["seed"] and spec["rules_source"] == "lishogi"
    assert not spec["ponder"] and spec["canonical_rules"] == design["rules"].split(",")
    assert spec["max_ply"] == design["limit"] == 4096
    for side, key in (("candidate", "C"), ("baseline", "G")):
        assert spec[side]["identity"]["hash"] == src[side]
        assert spec[side]["network_sha256"] == design["networks"][key]
        assert spec[side]["limit"]["nodes"] == src["nodes"]
        assert spec["hash_mb"][side] == src["hash_mb"] and spec["engine_threads"][side] == 1
    rows = []
    for n in range(1, src["pairs"] + 1):
        pair = read(d / "pairs" / f"{n:020d}.json")
        assert pair["pair_number"] == n
        prefix = pair["opening"]["moves"]
        assert 8 <= len(prefix) <= 12
        assert [g["candidate_color"] for g in pair["games"]] == ["black", "white"]
        for index, g in enumerate(pair["games"]):
            side = 1 - index
            moves = prefix.copy()
            for turn in g["turns"][: 60 + side - len(prefix)]:
                assert turn["side"] == ("black", "white")[len(moves) % 2]
                moves.append(turn["response"]["usi"])
            rows.append(dict(key=[n, index + 1], moves=moves, side=side, rules=design["rules"]))
    return rows


def main(base, ec, source, weights, work, label, lo, hi):
    design = read(HERE / "design.json")
    cfg = runpy.run_path(str(source / "play.py"))["config"](weights, design)
    api = runpy.run_path(str(base / "direct-screlu-resignation/replay.py"))
    engine = runpy.run_path(str(base / "direct-screlu-vertical-exchange/choose.py"))["engine"]
    play = runpy.run_path(str(base / "direct-screlu-opening-files/continue.py"))
    first = runpy.run_path(str(ec / "play.py"))
    rows = cases(design)
    assert __debug__ and label in ("G", "C") and 0 <= lo < hi <= len(rows)
    for idx in range(lo, hi):
        task = rows[idx]
        file = work / f"{idx:03d}-{label}.json"
        assert not file.exists()
        with ExitStack() as stack:
            players = first["players"](stack, engine, api, cfg, task, label, "C")
            segment, status, zero = first["play_until"](
                api, play["end_state"], players, task, design["nodes"]
            )
        history = task["moves"] + segment
        row = {
            "idx": idx,
            "start": task,
            "network": label,
            "segment": segment,
            "status": status,
            "zero": zero,
            "after": {},
        }
        if status == "ongoing":
            assert len(segment) == 60 and len(history) == 120 + task["side"]
            for late in "GC" if idx % 2 == 0 else "CG":
                with ExitStack() as stack:
                    pair = first["players"](stack, engine, api, cfg, task, late, "C")
                    row["after"][late] = play["play"](
                        api, pair, history, [], design["nodes"], design["rules"]
                    )
        with file.open("x") as stream:
            json.dump(row, stream, separators=(",", ":"))
        print(idx, label, len(segment), len(row["after"]), flush=True)


if __name__ == "__main__":
    main(*map(Path, sys.argv[1:6]), sys.argv[6], *map(int, sys.argv[7:]))
