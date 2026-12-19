"""Replay all finished paths and check the score contrasts by original opening."""

import json
from pathlib import Path
import runpy
import sys
import numpy as np


def verify(base, referee, work, report):
    design = json.loads(Path(__file__).with_name("design.json").read_bytes())
    check = runpy.run_path(str(base / "direct-screlu-vertical-exchange/paired.py"))["verify"]
    lines = []
    outcomes = np.empty((200, 2, 4), dtype=int)
    assert __debug__ and design["arms"] == ["GG", "GC", "CG", "CC"]
    for n in range(1, 201):
        path = Path("data/matches") / design["input"]["name"] / "pairs" / f"{n:020d}.json"
        record = json.loads(path.read_bytes())
        for j, g in enumerate(record["games"]):
            original = record["opening"]["moves"] + [t["response"]["usi"] for t in g["turns"]]
            prefix = original[: 61 - j]
            side = "white" if g["candidate_color"] == "black" else "black"
            assert side == ("white", "black")[j]
            for k, arm in enumerate(design["arms"]):
                row = json.loads((work / f"{2 * (n - 1) + j:03d}-{arm[0]}.json").read_bytes())
                assert prefix == row["start"]["moves"] and row["start"]["key"] == [n, j + 1]
                moves = prefix + row["segment"]
                assert all(len(prefix) < x <= len(moves) for x in row["zero"])
                status = row["status"]
                if row["after"]:
                    assert status == "ongoing" and len(moves) == 121 - j
                    game = row["after"][arm[1]]
                    if "depth_zero" in game:
                        assert all(
                            len(moves) < x <= len(moves) + len(game["moves"])
                            for x in game["depth_zero"]
                        )
                    moves += game["moves"]
                    status = game["status"]
                lines.append(json.dumps(dict(rules=design["rules"], moves=moves, status=status)))
                if status == "ongoing":
                    result = 3
                elif status.startswith("draw "):
                    result = 1
                else:
                    result = 2 * int(status.split()[1] == side)
                outcomes[n - 1, j, k] = result
        if n % 20 == 0:
            check(lines, referee)
            lines.clear()
    for k, arm in enumerate(design["arms"]):
        counts = np.bincount(outcomes[:, :, k].ravel(), minlength=4)
        assert counts[[2, 1, 0, 3]].tolist() == report["wdl_limit"][arm]
    scores = np.where(outcomes == 3, 1, outcomes) / 2
    for label, coef in (
        ("early_G", [-1, 0, 1, 0]),
        ("early_C", [0, -1, 0, 1]),
        ("late_G", [-1, 1, 0, 0]),
        ("late_C", [0, 0, -1, 1]),
        ("change", [1, -1, -1, 1]),
    ):
        est = report["contrasts"][label]
        pairs = (scores @ coef).mean(axis=1)
        m = pairs.mean()
        err = pairs.std(ddof=1) / np.sqrt(len(pairs))
        width = ((outcomes == 3) @ np.abs(coef)).mean() / 2
        np.testing.assert_allclose(
            [m, m - 1.96 * err, m + 1.96 * err, m - width, m + width],
            [est["mean"], *est["ci"], *est["bounds"]],
            atol=1e-12,
        )
    print("verified", outcomes.size)


if __name__ == "__main__":
    verify(*map(Path, sys.argv[1:4]), json.loads(Path(sys.argv[4]).read_bytes()))
