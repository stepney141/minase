"""Compare pair seeds, opening seeds, moves, and resulting boards across screening stages."""

import json
import subprocess
import sys
from hashlib import sha256
from pathlib import Path

RUNS = {
    "direct-screlu-mean-horse-vs-corrected-stc": 200,
    "direct-screlu-mean-horse-repeat-vs-corrected-stc": 200,
    "direct-screlu-kirin-second-rank-vs-corrected-stc": 200,
    "direct-screlu-combined-except-pawns-fixed-stc": 200,
    "direct-screlu-except-pawns-repeat-vs-corrected-stc": 200,
    "direct-screlu-mean-horse-vs-corrected-gate-stc": 3000,
    "direct-screlu-mean-horse-vs-corrected-gate-ltc": 1691,
}


def main(engine, network):
    if not __debug__:
        raise RuntimeError("use python3 without -O")
    assert (
        sha256(engine.read_bytes()).hexdigest()
        == "ec9183f1bffe0bfc872e97caa071c3b171fd58c3be8916cdc26ea649f56e9c5d"
    )
    assert (
        sha256(network.read_bytes()).hexdigest()
        == "d7a1edb63e8acab062eb24cc52fb137a610ffc8a94243c7a75f42c89e13f5451"
    )
    seeds, starts, lines = set(), set(), set()
    commands = [
        "usi",
        "setoption name RuleSet value lishogi",
        "setoption name USI_Hash value 2",
        f"setoption name EvalFile value {network.resolve()}",
        "isready",
        "usinewgame",
    ]
    for name, count in RUNS.items():
        directory = Path("data/matches") / name / "pairs"
        for i in range(1, count + 1):
            record = json.loads((directory / f"{i:020d}.json").read_bytes())
            assert record["pair_number"] == i
            opening = record["opening"]
            moves = tuple(opening["moves"])
            seeds.add(record["pair_seed"])
            starts.add(opening["seed"])
            lines.add(moves)
            commands.extend(["position startpos moves " + " ".join(moves), "d"])
    result = subprocess.run(
        [engine, "--protocol", "usi"],
        input="\n".join(commands + ["quit", ""]),
        capture_output=True,
        text=True,
        check=True,
    )
    assert not result.stderr and "error" not in result.stdout.lower()
    out = result.stdout.splitlines()
    assert "readyok" in out
    positions = [tuple(line.split()[1:3]) for line in out if line.startswith("sfen ")]
    count = sum(RUNS.values())
    assert len(positions) == count
    assert all(len(pos) == 2 and pos[1] in ("b", "w") for pos in positions)
    assert len(seeds) == len(starts) == len(lines) == len(set(positions)) == count
    print(count)


if __name__ == "__main__":
    main(*map(Path, sys.argv[1:]))
