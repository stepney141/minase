"""Trace static score differences to the earlier change to the piece-square table."""

import json
import runpy
import subprocess
import sys
from collections import Counter
from hashlib import sha256
from pathlib import Path


def details(api, proc, moves, side):
    api["send"](
        proc,
        "usinewgame",
        "position startpos moves " + " ".join(moves),
        "state",
        "eval",
    )
    state, *lines = api["read"](proc, "info string end")
    header, tail = state.split(" board ")
    board, color, status, condition = tail.split()
    assert header == "state rules L1,L2,P0,P3,R1,E1,E3" and color == "bw"[side]
    assert status == "status" and condition == "ongoing"
    assert "info string structure Direct" in lines
    fields = {}
    for field in ("evaluation", "linear", "nonlinear"):
        (found,) = [
            int(x.split()[-1])
            for x in lines
            if x.startswith("info string " + field + " ")
        ]
        fields[field] = found
    assert fields["evaluation"] == fields["linear"] + fields["nonlinear"]
    return board, fields


def decompose(row, parse, previous, library, delta, zeros, levels):
    q, _, diff, _ = previous["score"](row, library, parse, delta, zeros)
    groups = Counter()
    for f, r, name, black, promoted in parse(row["board"]):
        own = black == (row["side"] == 0)
        state = library["PROMOTED" if promoted else "BASE"][name]
        # Read the row for this exact perspective, independently of score().
        rank = 11 - r if row["side"] == 0 else r
        index = (state + (0 if own else 47)) * 144 + 12 * rank + 12 - f
        mean = levels[state] * (1 if own else -1)
        group = (
            "small"
            if state in (29, 30)
            else "lion"
            if state == 20
            else "major"
            if state in (35, 36, 37, 38, 10)
            else "others"
        )
        groups[group + "_mean"] += q * mean
        groups[group + "_square"] += q * (delta[index] - mean)
    error = 720 * diff - sum(groups.values())
    assert abs(error) < 1440
    groups["error"] = error
    return groups


def main(base, game, nets, old, raw):
    here = Path(__file__).parent
    previous = runpy.run_path(
        str(base / "direct-screlu-correction-along-paths/difference.py")
    )
    library, delta = previous["tables"](base.parent, old, nets)
    zeros = [0] * len(delta)
    parse = runpy.run_path(
        str(
            base.parents[1] / "audits/gen3-network-against-v2-6-0-2026-12-06/analyze.py"
        )
    )["pieces"]
    levels = [0] * 47
    sq = json.loads(
        (base / "direct-screlu-square-correction/networks.json").read_bytes()
    )
    for name, (state, total, numerator, value) in sq["levels"].items():
        assert (
            library["BASE"][name] == state
            and abs(total * value - numerator) * 2 <= total
        )
        levels[state] = value

    trial = json.loads((game / "combined.json").read_bytes())
    labels = trial["converted_sha256"]
    api = runpy.run_path(str(base / "direct-screlu-resignation/replay.py"))
    exe = Path("target/match-cache", trial["commit"], "minase")
    assert sha256(exe.read_bytes()).hexdigest() == trial["binary"]
    positions = json.loads(raw.read_bytes())
    original = positions["records"]
    starts, jobs = runpy.run_path(str(here / "forecast.py"))["roots"](
        game, base, trial, positions["case"]
    )
    assert starts == positions["openings"] and len(jobs) == len(original)
    for (row, _), stored in zip(jobs, original, strict=True):
        assert row.items() <= stored.items()
        row.update(values={}, components={})
    for k in ("u", "c"):
        path = nets / (sq[k]["sha256"] + ".bin")
        assert (
            sq[k]["sha256"]
            == json.loads((nets / "early-choice/design.json").read_bytes())["weights"][
                k
            ]
        )
        with subprocess.Popen(
            [exe, "--protocol", "usi"],
            text=True,
            stdin=subprocess.PIPE,
            stdout=subprocess.PIPE,
        ) as proc:
            try:
                api["setup"](proc, path, 99999, 4)
                for row, moves in jobs:
                    board, fields = details(api, proc, moves, row["side"])
                    assert board == row.setdefault("board", board)
                    row["values"][k] = fields["evaluation"]
                    row["components"][k] = fields
            finally:
                if proc.poll() is None:
                    api["send"](proc, "quit")
                if proc.wait(timeout=20):
                    raise RuntimeError(proc.returncode)
    assert labels["c"] == sq["c"]["sha256"]
    sums = Counter()
    for (row, _), stored in zip(jobs, original, strict=True):
        values = row["values"]
        assert values["c"] == stored["c"]["static"]
        sums.update(decompose(row, parse, previous, library, delta, zeros, levels))
        sums.update(
            g=stored["g"]["static"],
            c=values["c"],
            u=values["u"],
            positive_u=int(values["u"] > 0),
            zero_u=int(values["u"] == 0),
        )
    assert sum(
        sums[k] for k in sums if k.endswith(("_mean", "_square")) or k == "error"
    ) == 720 * (sums["c"] - sums["u"])
    return {"case": positions["case"], "n": len(jobs), "totals": sums}


if __name__ == "__main__":
    assert __debug__ and len(sys.argv) == 6
    print(json.dumps(main(*map(Path, sys.argv[1:])), indent=2))
