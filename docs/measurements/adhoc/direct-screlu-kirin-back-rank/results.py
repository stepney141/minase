"""Check complete histories and compute paired differences, by initial position."""

import json
import runpy
import subprocess
import sys
from collections import Counter
from pathlib import Path

import numpy as np


def observations(api, entry, moves):
    board = api["parse_board"](api["START"])
    side = entry["side"]
    start = len(entry["moves"]) + 1
    actual = entry["original"]
    (loc,) = [p for p, v in board.items() if v == ("o", side, False)]
    played = took = lost = at40 = later = False
    assert moves[: start - 1] == entry["moves"] and start <= 40
    for t, mv in enumerate(moves[:160], 1):
        coords = [(int(f), api["RANKS"].index(r)) for f, r in api["SQ"].findall(mv)]
        src, dest = coords[0], coords[-1]
        acting = src == loc
        if t <= start:
            assert loc is not None and api["owner_square"](side, *loc) == (7, 2)
        piece, owner, plus = board.pop(src)
        assert owner == (t - 1) % 2
        if acting:
            assert t >= start and (piece, owner) == ("o", side)
            loc = dest
            if t > start:
                played = True
        for square in coords[1:]:
            captured = board.pop(square, None)
            if captured is None:
                continue
            assert captured[1] != owner
            if acting:
                took = True
            elif square == loc:
                assert captured[:2] == ("o", side) and t > start
                loc = None
                lost = True
        board[dest] = (piece, owner, plus or mv.endswith("+"))
        if loc is not None:
            assert board[loc][:2] == ("o", side)
        back = loc is not None and not board[loc][2] and api["owner_square"](side, *loc) == (8, 1)
        if t == start:
            assert back == (mv == actual)
        if acting and t > start and back:
            later = True
        if t == 40:
            at40 = back
    return dict(moved_again=played, took=took, lost=lost, back_at_40=at40, later_visit=later)


def collect(folder, api, entries, limit, referee):
    payload = []
    results = []
    for i, entry in enumerate(entries):
        assert i == entry["index"] and entry["alternative"] != entry["original"]
        for label in ("alternative", "original"):
            f = folder / str(limit) / f"{i:04d}-{label}.json"
            line = json.loads(f.read_bytes())
            assert line["key"] == entry["key"] and line["label"] == label and line["limit"] == limit
            assert line["moves"][0] == entry[label]
            moves = entry["moves"] + line["moves"]
            status = line["status"]
            payload.append(
                json.dumps(
                    dict(moves=moves, status=status, rules="L1,L2,P0,P3,R1,E1,E3"),
                    separators=(",", ":"),
                )
            )
            cutoff = status == "ongoing"
            if cutoff or status.startswith("draw "):
                score = 0.5
            else:
                assert status.startswith(("win black ", "win white "))
                score = float(status.split()[1] == ("black", "white")[entry["side"]])
            results.append(
                dict(
                    index=i,
                    label=label,
                    key=entry["key"],
                    rank=entry["rank"],
                    plies=len(moves),
                    status=status,
                    score=score,
                    cutoff=cutoff,
                    **observations(api, entry, moves),
                )
            )
    readout = subprocess.check_output([referee], input="\n".join(payload) + "\n", text=True)
    assert list(map(int, readout.split())) == [len(results), sum(r["plies"] for r in results)]
    return results


def contrast(games):
    n = len(games) // 2
    assert n > 0 and len(games) == 2 * n
    for a, b in zip(games[::2], games[1::2], strict=True):
        assert a["key"] == b["key"] and (a["label"], b["label"]) == ("alternative", "original")
    rng = np.random.default_rng(1)
    weights = np.stack([np.bincount(rng.integers(n, size=n), minlength=n) for _ in range(10000)])
    out = dict(n=n, contrasts={})
    for k in ("score", "cutoff", "back_at_40", "moved_again", "took", "lost", "later_visit"):
        v = np.array([row[k] for row in games], dtype=float).reshape(n, 2)
        diff = v[:, 0] - v[:, 1]
        out["contrasts"][k] = dict(
            totals=v.sum(axis=0).tolist(),
            diff=float(diff.mean()),
            interval=np.percentile((weights @ diff) / n, (2.5, 97.5)).tolist(),
        )
        if k == "score":
            margin = sum(row["cutoff"] for row in games) / 2 / n
            out["sensitivity"] = [float(diff.mean()) + t * margin for t in (-1, 1)]
            out["scores"] = dict(Counter(f"{alt:g}/{actual:g}" for alt, actual in v))
            out["statuses"] = [dict(Counter(s["status"] for s in games[i::2])) for i in (0, 1)]
    return out


if __name__ == "__main__":
    base, mod, ref = map(Path, sys.argv[1:4])
    budget = int(sys.argv[4])
    rows = [json.loads(line) for line in (base / "turns.jsonl").read_bytes().splitlines()]
    assert len(rows) == len({tuple(row["key"][:2]) for row in rows}) == 190
    assert budget in json.loads((base / "design.json").read_bytes())["limits"]
    facts = collect(base, runpy.run_path(str(mod)), rows, budget, ref)
    results = {"all": contrast(facts)}
    for name, flag in (("top", True), ("other", False)):
        selected = [r for r in facts if (r["rank"] == 1) == flag]
        if selected:
            results[name] = contrast(selected)
    for title, obj in (("facts", facts), ("results", results)):
        with (base / f"{title}-{budget}.json").open("x") as out:
            json.dump(obj, out, indent=2, allow_nan=False)
