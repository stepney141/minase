"""Separate a shift towards one player from discrimination between wins and losses."""

import json
import sys
from pathlib import Path

import numpy as np


def summarize(path):
    raw = Path("data/matches", path.stem, "pairs")
    outcomes = {}
    for i in range(1, 201):
        pair = json.loads((raw / f"{i:020}.json").read_bytes())
        if pair["category"] is None:
            continue
        for j, game in enumerate(pair["games"], 1):
            result = game["termination"]
            if result["kind"] == "adjudicated_draw":
                continue
            assert result["kind"] == "adjudicated_win"
            outcomes[i, j] = result["winner"] == game["candidate_color"]
    cases = [json.loads(line) for line in path.read_bytes().splitlines()]
    for ply in (80, 156):
        selected = [r for r in cases if r["ply"] == ply and (r["pair"], r["game"]) in outcomes]
        won = np.asarray([outcomes[r["pair"], r["game"]] for r in selected])
        assert 0 < won.sum() < len(won)
        ids, indexes = np.unique([r["pair"] for r in selected], return_inverse=True)
        n = len(ids)
        draws = np.random.default_rng(1).multinomial(n, [1 / n] * n, size=1000)
        weight = draws[:, indexes].astype(float)
        wins, losses = weight[:, won], weight[:, ~won]
        total = wins.sum(axis=1) * losses.sum(axis=1)
        assert (total > 0).all()
        report = {}
        ordered = {}
        for key in ("none", "two", "other", "all"):
            score = np.array([r["scores"][key] for r in selected])
            comparisons = score[won, None] - score[~won]
            points = (np.sign(comparisons) + 1) / 2
            ordered[key] = ((wins @ points) * losses).sum(axis=1) / total
            report[key] = dict(
                favorable=int((score > 0).sum()),
                equal=int((score == 0).sum()),
                win_mean=float(score[won].mean()),
                loss_mean=float(score[~won].mean()),
                order=float(points.mean()),
            )
        for key, result in report.items():
            diff = ordered[key] - ordered["none"]
            result["change_interval"] = np.percentile(diff, [2.5, 97.5]).tolist()
        print(
            json.dumps(
                dict(name=path.stem, ply=ply, games=len(won), wins=int(won.sum()), scores=report),
                allow_nan=False,
            )
        )


if __name__ == "__main__":
    for path in sys.argv[1:]:
        summarize(Path(path))
