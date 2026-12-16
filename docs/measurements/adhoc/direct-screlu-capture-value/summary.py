"""Compute paired means by initial piece type, keeping attackers and victims separate."""

import json
import runpy
import sys
from collections import Counter
from pathlib import Path

import numpy as np


def split(raw, horizon, groups, price, weights):
    # Ordered by opening, game, role, initial type, and accounting entry.
    values = np.array(
        [
            [[[item["ledger"][k] for k in groups] for item in game[horizon]] for game in pair]
            for pair in raw
        ]
    )
    assert values.shape == (200, 2, 2, len(groups), 3)
    players = values.sum(axis=3)
    assert np.array_equal(players[:, :, 0, 0], players[:, :, 1, 2])
    assert np.array_equal(players[:, :, 1, 0], players[:, :, 0, 2])
    converted = players[:, :, :, 0] + players[:, :, :, 1]
    carried = players[:, :, :, 1] - players[:, :, :, 2]
    assert np.array_equal(
        converted[:, :, 0] - converted[:, :, 1], carried[:, :, 0] - carried[:, :, 1]
    )
    victims = []
    for index in (0, 1):
        ledger = values[:, :, index, :, :].sum(axis=(0, 1))
        v = Counter()
        for pair in raw:
            for game in pair:
                v.update(game[horizon][index]["targets"])
        totals = {}
        for g, row in zip(groups, ledger, strict=True):
            targets = {
                key.split(".")[1]: count for key, count in v.items() if key.startswith(g + ".")
            }
            assert (
                sum(price(key[-1], key.startswith("+")) * n for key, n in targets.items()) == row[0]
            )
            totals[g] = targets
        victims.append(totals)

    def estimate(x):
        assert x.shape == (200, 2, 2, 3)
        data = x.mean(axis=1)
        scored = np.stack(
            [
                data[:, :, 0],
                data[:, :, 1],
                data[:, :, 2],
                data[:, :, 0] + data[:, :, 1],
                data[:, :, 1] - data[:, :, 2],
            ],
            axis=2,
        )
        diffs = scored[:, 0, :] - scored[:, 1, :]
        interval = np.quantile((weights @ diffs) / 200, [0.025, 0.975], axis=0)
        return np.vstack((scored.mean(axis=0), diffs.mean(axis=0), interval)).T.tolist()

    matrix = {k: estimate(values[:, :, :, j, :]) for j, k in enumerate(groups)}
    matrix["RB"] = estimate(
        values[:, :, :, groups.index("R"), :] + values[:, :, :, groups.index("B"), :]
    )
    matrix["all"] = estimate(players)
    assert matrix["all"][3][2:] == matrix["all"][4][2:]
    return dict(matrix=matrix, targets=victims)


def run(dest, legacy_path, names):
    src = Path(__file__).parent
    policy = json.loads((src / "plan.json").read_bytes())
    groups = runpy.run_path(str(src / "value.py"))["GROUPS"]
    price = runpy.run_path(str(legacy_path))["value"]
    weights = np.random.default_rng(1).multinomial(200, [1 / 200] * 200, 10000)
    for name in names:
        assert name in policy["runs"]
        games = json.loads((dest / (name + ".json")).read_bytes())
        out = {str(h): split(games, str(h), groups, price, weights) for h in policy["horizons"]}
        with (dest / (name + ".prices.json")).open("x") as f:
            json.dump(out, f, separators=(",", ":"), allow_nan=False)
        print(name, out["160"]["matrix"]["RB"][0], flush=True)


if __name__ == "__main__":
    run(Path(sys.argv[1]), Path(sys.argv[2]), sys.argv[3:])
