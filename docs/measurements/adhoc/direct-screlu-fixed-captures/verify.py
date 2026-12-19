"""Independently check the material in each position printed by the engine."""

import hashlib
import json
import runpy
import subprocess
import sys
from pathlib import Path


def verify(base, combined, work, net):
    assert __debug__
    legacy = runpy.run_path(
        str(base.parent.parent / "audits/gen3-network-against-v2-6-0-2026-12-06/analyze.py")
    )
    plan = json.loads(combined.read_bytes())
    policy = json.loads((Path(__file__).parent / "study.json").read_bytes())
    assert hashlib.sha256(combined.read_bytes()).hexdigest() == policy["source"]
    command, options = legacy["engine"](plan["commit"], plan["rules"], net)
    assert hashlib.sha256(Path(net).read_bytes()).hexdigest() == plan["converted_sha256"]["c"]
    binary = hashlib.sha256(Path(command[0]).read_bytes()).hexdigest()
    for a, b in policy["pairs"]:
        for tag in (a, b):
            name = plan["folders"][tag]
            manifest = json.loads(Path("data/matches", name, "manifest.json").read_bytes())
            assert all(
                manifest[side]["identity"]["sha256"] == binary for side in ("candidate", "baseline")
            )
            rows = json.loads((work / (name + ".json")).read_bytes())
            lines = ["usi", options.rstrip(), "setoption name USI_Hash value 2", "isready"]
            expected = []
            for n, pair in enumerate(rows, 1):
                run = json.loads(Path("data/matches", name, "pairs", f"{n:020d}.json").read_bytes())
                for game, ledger in zip(run["games"], pair, strict=True):
                    moves = run["opening"]["moves"] + [t["response"]["usi"] for t in game["turns"]]
                    for h in (100, 160):
                        lines.append("usinewgame")
                        lines.extend([legacy["position_command"](moves[:h]).rstrip(), "d"])
                        values = ledger[str(h)][1]["ledger"].values()
                        enemy = ledger[str(h)][0]["ledger"].values()
                        net = sum(t + p for t, p, _ in values) - sum(t + p for t, p, _ in enemy)
                        expected.append(net if game["candidate_color"] == "white" else -net)
            lines.append("quit")
            out = subprocess.run(
                command, input="\n".join(lines) + "\n", capture_output=True, text=True, check=True
            )
            assert "readyok" in out.stdout.splitlines() and not out.stderr
            assert "info string error" not in out.stdout
            boards = [r.split()[1] for r in out.stdout.splitlines() if r.startswith("sfen ")]
            assert len(boards) == 800 and [legacy["material"](s) for s in boards] == expected
            print(tag, len(boards), flush=True)


if __name__ == "__main__":
    verify(*map(Path, sys.argv[1:]))
