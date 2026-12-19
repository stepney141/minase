"""Check the October binaries against the four previously verified Rust searches."""

import json
import random
import subprocess
import sys
from hashlib import sha256
from pathlib import Path


def main(work, heads, inputs):
    plan = json.loads((work.parent / "policy.json").read_bytes())
    nets = {label: (inputs / label / "nnue.bin").read_bytes() for label in plan["sha256"]}
    rows = list(map(json.loads, (heads / "all.jsonl").read_bytes().splitlines()))
    positions = {row["index"]: i for i, row in enumerate(rows)}
    chosen = sorted(random.Random(6813370).sample(range(len(rows)), 32))
    assert {label: sha256(net).hexdigest() for label, net in nets.items()} == plan["sha256"]
    assert len({v for v in plan["sha256"].values()}) == 4
    for label in nets:
        exe = work / label
        data = exe.read_bytes()
        assert [key for key, value in nets.items() if value in data] == [label]
        first = (heads / (label + "-regular.jsonl")).read_bytes()
        subset = list(
            map(json.loads, (heads / (label + "-checked.jsonl")).read_bytes().splitlines())
        )
        checks = list(map(json.loads, first.splitlines()))
        assert len(checks) == len(rows) == len(positions)
        checked = [positions[item["index"]] for item in subset]
        assert len(checked) == 5 and [checks[i] for i in checked] == subset
        samples = sorted(set(chosen + checked))
        with subprocess.Popen(
            [exe, "--protocol", "usi", "--rules", "L1,L3,P0,P5,P6,R2,E1,E2"],
            text=True,
            stdin=subprocess.PIPE,
            stdout=subprocess.PIPE,
        ) as engine:

            def send(msg):
                print(msg, file=engine.stdin, flush=True)

            def until(key):
                lines = []
                for line in engine.stdout:
                    line = line.strip()
                    lines.append(line)
                    if line.split(" ")[0] == key:
                        return lines
                    if "error" in line.lower():
                        raise ValueError(line)
                raise EOFError(lines[-3:])

            try:
                send("usi")
                declared = until("usiok")
                assert "id name minase 2.4.0" in declared
                for k, v in [("USI_Hash", 256), ("Threads", 1), ("ResignValue", 99999)]:
                    send(f"setoption name {k} value {v}")
                send("isready")
                until("readyok")
                for i in samples:
                    ref = checks[i]
                    assert rows[i]["index"] == ref["index"]
                    send("usinewgame")
                    send("position startpos moves " + " ".join(rows[i]["moves"]))
                    send("go nodes 20000")
                    lines = until("bestmove")
                    best = lines[-1].split()[1]
                    assert lines[-2] in ("info string stop nodes", "info string stop depth")
                    assert best == ref["best"], (label, i, lines[-3:], ref)
                    vals = [
                        line.split()
                        for line in lines
                        if line.startswith("info depth ")
                        and " score " in line
                        and " lowerbound " not in line
                    ][-1]
                    assert int(vals[2]) == ref["depth"], (vals, ref)
                    k = vals.index("score")
                    if vals[k + 1] == "cp":
                        assert int(vals[k + 2]) == ref["score"], (vals, ref)
                    else:
                        score = ref["score"]
                        assert vals[k + 1] == "mate" and abs(score) >= 29000
                        moves = max(0, 30000 - abs(score) - 2)
                        signed = ("-" if score < 0 else "") + str(moves)
                        if score > 0 and moves == 0:
                            signed = "+0"
                        assert vals[k + 2] == signed, (vals, ref)
                    send("gameover draw")
                send("quit")
                assert engine.wait(timeout=15) == 0
            finally:
                if engine.poll() is None:
                    engine.terminate()
        print(label, sha256(data).hexdigest(), len(samples), flush=True)


if __name__ == "__main__":
    assert __debug__
    main(*map(Path, sys.argv[1:]))
