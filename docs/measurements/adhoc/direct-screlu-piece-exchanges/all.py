"""Track the starting pieces in both colors through the last recorded move."""

import json
import re
import runpy
import subprocess
import sys
from pathlib import Path

import numpy as np

FIELDS = (
    "pieces",
    "moved",
    "took",
    "lost",
    "took_alive",
    "never_moved_lost",
    "first_take_late",
    "promoted",
)
KINDS = "rbhdqo"


def final_states(engine, name, games):
    codes = json.loads(Path("data/matches", name, "manifest.json").read_bytes())["canonical_rules"]
    rules = ",".join(codes)
    script = "usi\nsetoption name RuleSet value " + rules + "\n"
    script += "setoption name Threads value 1\nsetoption name USI_Hash value 1\n"
    for moves, _ in games:
        script += "usinewgame\nposition startpos moves " + " ".join(moves) + "\nstate\n"
    read = subprocess.run(
        [engine, "--protocol", "usi"],
        check=True,
        capture_output=True,
        text=True,
        input=script + "quit\n",
        timeout=240,
    )
    assert "error" not in read.stdout.lower(), read.stdout[-400:]
    states = [s for s in read.stdout.splitlines() if s.startswith("state ")]
    assert len(states) == len(games) and all(
        s.startswith("state rules " + rules + " board ") for s in states
    )
    return states


def lifecycle(api, start, moves, state):
    owner = {s: s for s in start}
    history = {s: {} for s in start}
    for ply, move in enumerate(moves, 1):
        src, *path = [(int(f), api["RANKS"].index(r)) for f, r in api["SQ"].findall(move)]
        tag = owner.pop(src)
        assert start[tag][1] == (ply - 1) % 2 and len(path) in (1, 2)
        history[tag].setdefault("moved", ply)
        for pos in path:
            victim = owner.pop(pos, None)
            if victim is None:
                continue
            assert start[victim][1] != start[tag][1] and "lost" not in history[victim]
            history[victim]["lost"] = ply
            history[tag].setdefault("took", ply)
        if move.endswith("+"):
            assert "promoted" not in history[tag]
            history[tag]["promoted"] = ply
        owner[path[-1]] = tag
    assert set(owner.values()) == {t for t, v in history.items() if "lost" not in v}
    layout = state.split()[4]
    assert state.split()[5] == "bw"[len(moves) % 2]
    expected = {}
    for rank, row in enumerate(layout.split("/")):
        file = 12
        for part in re.findall(r"\d+|\+?[a-zA-Z]", row):
            if part.isdigit():
                file -= int(part)
            else:
                expected[(file, rank)] = (part[-1].lower(), int(part[-1].islower()), part[0] == "+")
                file -= 1
        assert file == 0
    assert expected == {sq: (*start[t][:2], "promoted" in history[t]) for sq, t in owner.items()}
    return history


def stats(entry, ply):
    def by(field):
        return field in entry and entry[field] <= ply

    moved, took, lost = (by(k) for k in ("moved", "took", "lost"))
    return (
        1,
        moved,
        took,
        lost,
        took and not lost,
        not moved and lost,
        took and entry["took"] > 100,
        by("promoted"),
    )


def counts(api, d, name, engine):
    positions = runpy.run_path(str(d / "departures.py"))["games"]
    start = api["parse_board"](api["START"])
    observ = (d / (name + ".jsonl")).read_bytes().splitlines()
    rays = (d / (name + ".rays.jsonl")).read_bytes().splitlines()
    table = np.zeros((len(observ), 2, 2, 3, len(KINDS), len(FIELDS)), int)
    games = list(positions(api, name))
    histories = []
    states = final_states(engine, name, games)
    openings = []
    for i, ((moves, j), saved, ray) in enumerate(zip(games, observ, rays, strict=True)):
        row = json.loads(saved)
        assert row["pair"] == i // 2 + 1 and j == i % 2 and row["game"] == j + 1
        assert row["candidate"] == ("black", "white")[j] and len(moves) == row["plies"]
        openings.append([row["opening"], row["candidate"]])
        quiet = {(int(b), k + str(f)): x[2] >= 20 for b, k, f, *_, x in json.loads(ray)}
        assert len(quiet) == 20
        state = states[i]
        result = state.split(" status ")[1]
        ending = row["outcome"]
        if "winner" in ending:
            assert result.startswith("win " + ending["winner"] + " ")
        elif ending["kind"] == "cutoff":
            assert result == "ongoing"
        else:
            assert result.startswith("draw ")
        history = lifecycle(api, start, moves, state)
        histories.append(
            (
                len(moves),
                row["valid"],
                [
                    (start[tag][0], s)
                    for tag, s in history.items()
                    if start[tag][1] == j and start[tag][0] in KINDS
                ],
            )
        )
        for loc, (kind, side, _) in start.items():
            if kind not in KINDS:
                continue
            role = int(j != side)
            tag = kind + str(api["owner_square"](side, *loc)[0])
            block = int(quiet[role, tag])
            record = history[loc]
            for t, limit in enumerate((100, 160, len(moves))):
                if t == 2 and not row["valid"]:
                    continue
                table[i, role, block, t, KINDS.index(kind)] += stats(record, limit)
    events = json.loads((d / (name + ".events.json")).read_bytes())
    for role in (0, 1):
        summary = table[:, role].sum(axis=(0, 1))
        for t, n in enumerate(("100", "160")):
            for k, kind in enumerate(KINDS):
                s = events[role][n][kind]
                for field in ("moved", "took", "lost", "promoted", "lost_before_moving"):
                    index = 5 if field == "lost_before_moving" else FIELDS.index(field)
                    assert summary[t, k, index] == s[field]
    return openings, table, histories


def summarize(raw):
    return {
        label: {
            kind: dict(zip(FIELDS, raw[t, j].tolist(), strict=True)) for j, kind in enumerate(KINDS)
        }
        for t, label in enumerate(("100", "160", "end"))
    }


def compare(a, b):
    keys, values, histories = a
    assert keys == b[0] and len(keys) % 2 == 0
    n = len(keys) // 2
    labels = ["100", "160"]
    endpoints = [(values[:, 0, :, t] - b[1][:, 0, :, t]).sum(axis=1) for t in (0, 1)]
    if all(valid for rows in [histories, b[2]] for _, valid, _ in rows):
        labels += ["end", "common"]
        common = np.zeros((2, len(keys), len(KINDS), len(FIELDS)), int)
        for i, pair in enumerate(zip(histories, b[2], strict=True)):
            limit = min(row[0] for row in pair)
            for j, (_, _, observed) in enumerate(pair):
                for kind, entry in observed:
                    common[j, i, KINDS.index(kind)] += stats(entry, limit)
        endpoints += [(values[:, 0, :, 2] - b[1][:, 0, :, 2]).sum(axis=1), common[0] - common[1]]
    diff = np.stack(endpoints, axis=1)
    assert not np.any(diff[:, :, :, 0])
    units = diff.reshape(n, 2, -1).sum(axis=1)
    rng = np.random.default_rng(1)
    weights = np.stack([np.bincount(rng.integers(n, size=n), minlength=n) for _ in range(10000)])
    scale = np.tile(np.repeat([2, 2, 2, 2, 1, 1], len(FIELDS)), len(labels)) * len(keys)
    scores = (
        np.stack([units.sum(axis=0), *np.percentile(weights @ units, [2.5, 97.5], axis=0)]) / scale
    )
    out = scores.T.reshape(len(labels), len(KINDS), len(FIELDS), 3)
    return {
        label: {k: dict(zip(FIELDS, out[t, j].tolist(), strict=True)) for j, k in enumerate(KINDS)}
        for t, label in enumerate(labels)
    }


if __name__ == "__main__":
    module, directory, engine, *names = sys.argv[1:]
    api = runpy.run_path(module)
    trials = {}
    for name in names:
        if "=" in name:
            x, y = name.split("=")
            report = compare(trials[x], trials[y])
        else:
            trials[name] = counts(api, Path(directory), name, engine)
            total = trials[name][1].sum(axis=0)
            report = [
                dict(all=summarize(side.sum(axis=0)), quiet=summarize(side[1])) for side in total
            ]
        print(json.dumps(dict(run=name, result=report), allow_nan=False), flush=True)
