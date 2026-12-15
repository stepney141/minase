"""Evaluate the published P networks with the same executable as the second-generation search."""

import json
import re
import runpy
import subprocess
import sys
from hashlib import sha256
from pathlib import Path

DIGESTS = [
    "b2a0a450106bb3311f8ffe94f3bee17501347dabe93ecbc499827c66e07f0445",
    "2c0236dd6fac64bcca3cd9e548b6760006dc2240debcc0c1c1d2e9157bf02ec9",
    "736227caec4d391a73595b47be877dccb06a570baae18e0ca0030b2c0dba0129",
    "cbbccf6f5ee7097fd890086d2cf4bca72ed969da28353cb0c4a2f4d781acc244",
]


def collect(command, network, rows, divisor):
    moves = []
    for p in rows:
        moves.extend(["position startpos moves " + " ".join(p["moves"]), "eval"])
    commands = [
        "usi",
        "setoption name RuleSet value L1,L3,P0,P5,P6,R2,E1,E2",
        "setoption name EvalFile value " + str(network),
        "isready",
        *moves,
        "quit",
    ]
    proc = subprocess.run(
        [command, "--protocol", "usi"],
        input="\n".join(commands) + "\n",
        text=True,
        capture_output=True,
        check=True,
    )
    assert not proc.stderr and "info string error" not in proc.stdout
    assert "info string network_sha256 " + network.stem + "\n" in proc.stdout
    columns = ("evaluation", "psqt", "dense", "fv-scale")
    record = {
        name: [
            int(x)
            for x in re.findall("^info string " + name + r" (-?\d+)$", proc.stdout, re.MULTILINE)
        ]
        for name in columns
    }
    for v, psqt, dense, scale in zip(*record.values(), strict=True):
        assert scale == divisor and abs(v) < 28999 and int((psqt + dense) / scale) == v
    assert len(record["evaluation"]) == len(rows)
    return record


def run(app, folder, values):
    command = Path("target/match-cache/f2eb705febe317229addc561ff8a0838c545e2eb/minase")
    assert (
        sha256(command.read_bytes()).hexdigest()
        == "73e8ad005b91494494beba5c2b56dd032890f8934f1ca5f149c7c22e8ae53a1d"
    )
    rows, _ = runpy.run_path(str(app / "score.py"))["read"]()
    for i, digest in enumerate(DIGESTS):
        info = json.loads(
            Path(f"data/nnue-generation-iteration/gen-{i}/generation.json").read_bytes()
        )
        network = Path(info["network_path"])
        assert (
            network.stem
            == info["network_sha256"]
            == digest
            == sha256(network.read_bytes()).hexdigest()
        )
        record = collect(command, network, rows, 1 if i == 0 else 11)
        if i == 0:
            assert set(record["dense"]) == {0}
        if i == 3:
            assert record == json.loads((values / "gen3.json").read_bytes())
        path = folder / f"gen{i}.json"
        with path.open("x") as f:
            json.dump(record, f, separators=(",", ":"))
        print(i, len(rows), sha256(path.read_bytes()).hexdigest(), flush=True)


if __name__ == "__main__":
    run(*map(Path, sys.argv[1:]))
