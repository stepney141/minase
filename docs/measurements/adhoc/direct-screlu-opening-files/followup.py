"""Count actions by the same rooks and bishops after promotion, in both branches."""

import json
import runpy
import sys
from hashlib import sha256
from pathlib import Path

import numpy as np


def flags(target, other, limit):
    def happened(piece, event):
        return event in piece and piece[event] <= limit

    return {
        "took": any(happened(p, "took") for p in target),
        "lost": any(happened(p, "lost") for p in target),
        "before": any(happened(p, "lost_before_moving") for p in target),
        "kept": any(happened(p, "took") and not happened(p, "lost") for p in target),
        "other_moved": any(happened(p, "moved") for p in other),
        "other_took": any(happened(p, "took") for p in other),
    }


def contrast(rows):
    n = len(rows) // 2
    assert n in (128, 12)
    for a, b in zip(rows[::2], rows[1::2], strict=True):
        assert a["key"] == b["key"] and (a["label"], b["label"]) == ("open", "closed")
    out = {}
    sample = np.random.default_rng(1).integers(n, size=(10000, n))
    for t in (100, 160):
        out[t] = {}
        for field in rows[0][t]:
            values = np.array([row[t][field] for row in rows], dtype=int).reshape(n, 2)
            diff = values[:, 0] - values[:, 1]
            out[t][field] = {
                "totals": values.sum(axis=0).tolist(),
                "diff": float(diff.mean()),
                "interval": np.percentile(
                    diff[sample].mean(axis=1), (2.5, 97.5)
                ).tolist(),
            }
    return out


def run(folder, mob, module):
    base = Path(__file__).parent
    design = json.loads((base / "followup.json").read_bytes())
    assert (
        sha256((folder / "selected.json").read_bytes()).hexdigest()
        == design["sample_sha256"]
    )
    api = runpy.run_path(str(module))
    start = api["parse_board"](api["START"])
    events = runpy.run_path(str(mob / "events.py"))["events"]
    games = runpy.run_path(str(base / "report.py"))["collection"](folder)
    facts = json.loads((folder / "items.json").read_bytes())
    results = {"primary": [], "secondary": []}
    for game, fact in zip(games, facts, strict=True):
        assert all(
            game[k] == fact[k] for k in ("key", "group", "label", "opened", "status")
        )
        history = events(api, start, game["moves"])
        target, other = [], []
        for sq, (kind, side, _) in start.items():
            if side != game["side"] or kind not in ("r", "b"):
                continue
            name = kind + str(api["owner_square"](side, *sq)[0])
            if name in game["opened"]:
                target.append(history[sq])
            else:
                other.append(history[sq])
        assert len(target) == len(game["opened"]) and len(target) + len(other) == 4
        row = {"key": game["key"], "label": game["label"]}
        for limit in (100, 160):
            row[limit] = flags(target, other, limit)
        assert row[100]["before"] == fact["captured_first"]
        assert fact["missing"] == any(
            "lost" in p and p["lost"] <= 100 and "promoted" not in p for p in target
        )
        results[game["group"]].append(row)
    return {k: contrast(rows) for k, rows in results.items()}


if __name__ == "__main__":
    print(json.dumps(run(*map(Path, sys.argv[1:])), indent=2, allow_nan=False))
