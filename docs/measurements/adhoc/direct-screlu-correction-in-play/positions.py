"""Evaluate the same positions from recorded matches with four linear terms."""

import json
import re
import runpy
import sys
from hashlib import sha256
from pathlib import Path

import numpy as np

NETS = {
    "none": "d45c5cb256bf20f9aa9c5357154eed5296e88c820f2f96edd00423cfdb505264.bin",
    "two": "a7ad19ecd8f4d0d2798c2719ae0ce80e8574e082960f8275c0b0e02946d81273.bin",
    "other": "11b61aa3a833795f924844be464b80aa26ac35296f5f440174ccda53aa3a7f5c.bin",
    "all": "d7a1edb63e8acab062eb24cc52fb137a610ffc8a94243c7a75f42c89e13f5451.bin",
}


def games(name, n):
    root = Path("data/matches", name)
    assert json.loads((root / "manifest.json").read_bytes())["rules_source"] == "lishogi"
    for number in range(1, n + 1):
        pair = json.loads((root / "pairs" / f"{number:020}.json").read_bytes())
        assert pair["pair_number"] == number
        assert [g["candidate_color"] for g in pair["games"]] == ["black", "white"]
        for j, game in enumerate(pair["games"]):
            line = pair["opening"]["moves"] + [t["response"]["usi"] for t in game["turns"]]
            for ply in (80, 156):
                if len(line) > ply:
                    yield dict(pair=number, game=j + 1, ply=ply, moves=line[:ply])


def run(check, exe, net, cmds):
    assert sha256(net.read_bytes()).hexdigest() == net.stem
    rows = check["run"](exe, net, "lishogi", cmds, 4)
    states = []
    values = {k: [] for k in ("evaluation", "linear", "nonlinear")}
    for line in rows:
        if line.startswith("state "):
            hit = re.fullmatch(
                r"state rules L1,L2,P0,P3,R1,E1,E3 board (\S+) b status ongoing", line
            )
            states.append(hit.group(1))
        for key, v in values.items():
            if line.startswith("info string " + key + " "):
                v.append(int(line.split()[3]))
    assert all(len(v) == len(states) > 0 for v in values.values())
    linear, other = np.array(values["linear"]), np.array(values["nonlinear"])
    assert np.array_equal(values["evaluation"], np.clip(linear + other, -28999, 28999))
    return states, linear, other


def main(scripts, exe, directory, name, n):
    docs = scripts / "direct-screlu-evaluation"
    check = runpy.run_path(str(docs / "direct-screlu-evaluation-compatibility/compat.py"))
    counts = runpy.run_path(str(docs / "direct-screlu-evaluation-placement/presence.py"))["counts"]
    selected = list(games(name, n))
    commands = "".join(
        check["A"]["position_command"](r["moves"]) + "state\neval\n" for r in selected
    )
    scores = {}
    for kind, file in NETS.items():
        board, linear, nonlinear = run(check, exe, directory / file, commands)
        if kind == "none":
            ref = board
            common = nonlinear
        assert ref == board and np.array_equal(nonlinear, common)
        raw = linear + nonlinear
        assert np.max(np.abs(raw)) < 28999
        scores[kind] = raw
    assert len(ref) == len(selected)
    cross = scores["all"] + scores["none"] - scores["other"] - scores["two"]
    assert np.max(np.abs(cross)) <= 2
    for i, (row, board) in enumerate(zip(selected, ref, strict=True)):
        color = row["game"] - 1
        amount = [counts(board, side, row["ply"]) for side in (color, 1 - color)]
        value = {k: int(v[i]) * (1 - 2 * color) for k, v in scores.items()}
        print(
            json.dumps(
                dict(
                    pair=row["pair"], game=row["game"], ply=row["ply"], amount=amount, scores=value
                )
            ),
            flush=True,
        )


if __name__ == "__main__":
    main(*map(Path, sys.argv[1:4]), sys.argv[4], int(sys.argv[5]))
