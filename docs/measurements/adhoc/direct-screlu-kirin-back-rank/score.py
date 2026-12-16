"""Attribute the static preference for a kirin retreat to its midgame table."""

import hashlib
import json
import runpy
import subprocess
import sys
from pathlib import Path

import numpy as np

BEFORE = "d45c5cb256bf20f9aa9c5357154eed5296e88c820f2f96edd00423cfdb505264"
AFTER = "d7a1edb63e8acab062eb24cc52fb137a610ffc8a94243c7a75f42c89e13f5451"


def quartiles(values):
    return np.percentile(values, [0, 25, 50, 75, 100]).tolist()


def scores(dest, base, lookup, markers, legacy):
    def load(name):
        return runpy.run_path(str(base / name))

    compat = load("direct-screlu-evaluation/direct-screlu-evaluation-compatibility/compat.py")
    components = load("adhoc/direct-screlu-correction-by-piece/static.py")
    sources = load("adhoc/direct-screlu-correction-and-piece-removal/source.py")
    parse = runpy.run_path(str(legacy))["pieces"]
    design = json.loads((dest / "design.json").read_bytes())
    program = Path("target/match-cache", design["subject"], "minase")
    assert (
        hashlib.sha256(program.read_bytes()).hexdigest()
        == "ec9183f1bffe0bfc872e97caa071c3b171fd58c3be8916cdc26ea649f56e9c5d"
    )
    turns = (dest / "turns.jsonl").read_bytes()
    assert (
        hashlib.sha256(turns).hexdigest()
        == "737983a6acde05f1e16157d49397cc964161bdf4df567d2d553c147993c20b59"
    )
    games = [json.loads(t) for t in turns.splitlines()]
    lines = []
    for r in games:
        prefix = r["moves"]
        assert len(prefix) % 2 == r["side"]
        lines.extend([prefix, prefix + [r["original"]], prefix + [r["alternative"]]])
    assert len(lines) == 570
    flags = subprocess.run(
        [markers],
        input="".join(" ".join(z) + "\n" for z in lines),
        check=True,
        text=True,
        capture_output=True,
    ).stdout.splitlines()
    commands = "".join(compat["A"]["position_command"](z) + "state\neval\n" for z in lines)
    old, new = [
        sources["sections"]((lookup / (k + ".bin")).read_bytes()) for k in ("before", "corrected")
    ]
    assert [k for k in new if new[k] != old[k]] == ["linear_midgame"]
    state = components["BASE"]["O"]
    assert state == 45

    # Report the isolated change for each source and target across perspectives.
    def entry(f, r):
        u = state * 144 + (r - 1) * 12 + 12 - f
        t = (state + 47) * 144 + (12 - r) * 12 + 12 - f
        x, y = [a["linear_midgame"][u] for a in (old, new)]
        assert y - x == old["linear_midgame"][t] - new["linear_midgame"][t]
        return [x / 8, y / 8, (y - x) / 8]

    cells = [entry(7, 2), entry(8, 1)]
    assert cells == [[447.75, 362.25, -85.5], [446.25, 441.125, -5.125]]
    mid = np.asarray(new["linear_midgame"], dtype=np.int64)
    end = np.asarray(new["linear_endgame"], dtype=np.int64)
    base_mid = np.asarray(old["linear_midgame"], dtype=np.int64)
    excluded = mid.copy()
    for offset in (state, state + 47):
        ix = slice(offset * 144, (offset + 1) * 144)
        excluded[ix] = base_mid[ix]
    saved = {}
    for name, digest, table in [("raw", BEFORE, base_mid), ("corrected", AFTER, mid)]:
        net = Path("data/direct-screlu-evaluation", digest + ".bin")
        assert hashlib.sha256(net.read_bytes()).hexdigest() == digest
        out = compat["run"](program, net, "lishogi", commands, 1)
        values = {
            key: np.array(
                [int(s.split()[3]) for s in out if s.startswith("info string " + key + " ")],
                dtype=np.int64,
            )
            for key in ("linear", "nonlinear", "evaluation")
        }
        records = []
        for moves, s in zip(lines, [v for v in out if v.startswith("state ")], strict=True):
            _, _, rules, _, board, stm, _, status = s.split()
            assert (
                stm == "bw"[len(moves) % 2]
                and rules == "L1,L2,P0,P3,R1,E1,E3"
                and status == "ongoing"
            )
            records.append(dict(board=board, player=len(moves) % 2))

        def linear(m):
            return np.array(
                [
                    int(components["component"](parse, r, lion, m, end, mid - base_mid)[0] / 720)
                    for r, lion in zip(records, flags, strict=True)
                ]
            )

        assert np.array_equal(linear(table), values["linear"])
        assert np.array_equal(
            np.clip(values["linear"] + values["nonlinear"], -28999, 28999), values["evaluation"]
        )
        saved[name] = values
        if name == "corrected":
            alt = linear(excluded)
            saved["without"] = dict(
                linear=alt,
                nonlinear=values["nonlinear"],
                evaluation=np.clip(alt + values["nonlinear"], -28999, 28999),
            )
    assert np.array_equal(saved["raw"]["nonlinear"], saved["corrected"]["nonlinear"])
    score = {k: v["evaluation"].reshape(-1, 3) * np.array([1, -1, -1]) for k, v in saved.items()}
    preference = {k: t[:, 1] - t[:, 2] for k, t in score.items()}
    assert all(v.shape == (190,) for v in preference.values())
    gap = score["corrected"] - score["without"]
    result = dict(
        cells=cells,
        active=sum(f != "-" for f in flags),
        score={
            k: dict(positive=int(sum(x > 0)), tie=int(sum(x == 0)), quartiles=quartiles(x))
            for k, x in preference.items()
        },
        relative_to_start=quartiles(gap[:, 1] - gap[:, 0]),
        change=quartiles(preference["corrected"] - preference["without"]),
        from_negative=int(sum((preference["corrected"] > 0) & (preference["without"] < 0))),
        from_positive=int(sum((preference["corrected"] < 0) & (preference["without"] > 0))),
    )
    print(json.dumps(result, allow_nan=False))


if __name__ == "__main__":
    scores(*map(Path, sys.argv[1:6]))
