"""Check the decoded weights against direct feature sums on recorded human moves."""

import json
import runpy
import sys
from pathlib import Path

import numpy as np


def main(base, src, engine, positions, markers):
    check = runpy.run_path(
        str(
            base
            / "direct-screlu-evaluation/direct-screlu-evaluation-compatibility/compat.py"
        )
    )
    static = runpy.run_path(
        str(base / "adhoc/direct-screlu-correction-by-piece/static.py")
    )
    lookup = runpy.run_path(
        str(base / "adhoc/direct-screlu-correction-and-piece-removal/source.py")
    )
    before, after = [
        lookup["sections"]((src / (name + ".bin")).read_bytes())
        for name in ("before", "corrected")
    ]
    weights = json.loads((src / "weights.json").read_bytes())
    games = [json.loads(line) for line in positions.read_bytes().splitlines()]
    lions = markers.read_text().splitlines()
    assert len(games) == len(lions) == 11273
    stages = np.array([r["stage"] for r in games])
    cmd = "".join(
        check["A"]["position_command"](r["moves"].split()) + "eval\n" for r in games
    )
    mid = np.asarray(before["linear_midgame"], np.int64)
    end = np.asarray(before["linear_endgame"], np.int64)
    delta = np.asarray(after["linear_midgame"], np.int64) - mid
    scores = {}
    assert weights["assigned"] == 1159
    for key in ("reference", "sha256"):
        new = mid + delta
        if key == "sha256":
            for slot, sign in [(37, 1), (84, -1)]:
                group = slice(slot * 144, (slot + 1) * 144)
                new[group] = mid[group] + sign * 1159
            assert np.count_nonzero(new - mid - delta) == 288
            assert new.min() == weights["minimum"] and new.max() == weights["maximum"]
        linear = np.array(
            [
                static["component"](check["A"]["pieces"], r, t, new, end, delta)[0]
                for r, t in zip(games, lions, strict=True)
            ]
        )
        result = static["score"](engine, src / (weights[key] + ".bin"), cmd, check)
        assert np.array_equal(
            result["linear"], np.sign(linear) * (np.abs(linear) // 720)
        )
        scores[key] = result
    for key, values in scores.items():
        assert np.array_equal(values["nonlinear"], scores["reference"]["nonlinear"])
        change = values["evaluation"] - scores["reference"]["evaluation"]
        for stage in (40, 100):
            differences = change[stages == stage]
            print(
                json.dumps(
                    dict(
                        net=key,
                        stage=stage,
                        positions=len(differences),
                        changed=int(np.count_nonzero(differences)),
                        mean_absolute=float(np.abs(differences).mean()),
                        max_absolute=int(np.abs(differences).max()),
                    )
                )
            )


if __name__ == "__main__":
    main(*map(Path, sys.argv[1:]))
