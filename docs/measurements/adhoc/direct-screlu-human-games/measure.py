"""Compare the two evaluators with a cold search on each recorded position."""
import hashlib
import json
import re
import subprocess
import sys
from contextlib import contextmanager
from pathlib import Path


def read_until(engine, prefix):
    lines = []
    while True:
        line = engine.stdout.readline()
        if not line or "error" in line.lower():
            raise RuntimeError((line, lines[-2:]))
        lines.append(line.strip())
        if line.startswith(prefix):
            return lines


def only(lines, prefix):
    [text] = [x.removeprefix(prefix) for x in lines if x.startswith(prefix)]
    return text


@contextmanager
def start(engine, net):
    name = hashlib.sha256(net.read_bytes()).hexdigest()
    with subprocess.Popen([engine, "--protocol", "usi"], stdin=subprocess.PIPE,
                          stdout=subprocess.PIPE, text=True) as p:
        try:
            print("usi", "setoption name RuleSet value lishogi",
                  f"setoption name EvalFile value {net}", "setoption name Threads value 1",
                  "setoption name ResignValue value 99999", "setoption name USI_Hash value 32",
                  "isready", sep="\n", file=p.stdin, flush=True)
            lines = read_until(p, "readyok")
            assert only(lines, "info string network_sha256 ") == name == net.stem
            yield p
        finally:
            if p.poll() is None:
                print("quit", file=p.stdin, flush=True)
            if p.wait(timeout=20):
                raise RuntimeError(p.returncode)


def search(p, row):
    print("usinewgame", "position startpos moves " + row["moves"], "state", "moves", "eval",
          "go nodes 20000", sep="\n", file=p.stdin, flush=True)
    lines = read_until(p, "bestmove ")
    assert lines[0] == (f"state rules L1,L2,P0,P3,R1,E1,E3 board {row['board']} "
                        f"{'bw'[row['player']]} status ongoing")
    legal = only(lines, "moves ").split()
    score = int(only(lines, "info string evaluation "))
    kind = only(lines, "info string structure ")
    depth = [x for x in lines if x.startswith("info depth ")]
    last = re.fullmatch(r"info depth (\d+) score (cp|mate) ([+-]?\d+) nodes (\d+) "
                        r"nps \d+ time \d+ pv (\S+).*", depth[-1])
    if not last:
        raise ValueError(depth[-1])
    d, unit, value, nodes, mv = last.groups()
    assert 0 < int(nodes) <= 20000 and int(d) == len(depth)
    assert mv == only(lines, "bestmove ").split()[0] and mv in legal and row["move"] in legal
    reason = only(lines, "info string stop ")
    assert reason in ("nodes", "depth")
    return dict(stage=row["stage"], game=row["game"], kind=kind, static=score, unit=unit,
                score=int(value) if unit == "cp" else value, depth=int(d), nodes=int(nodes),
                legal=len(legal), best=mv, stop=reason)


def main(engine, inputs, net, output):
    rows = [json.loads(line) for line in inputs.read_text().splitlines()]
    with start(engine, net) as p, output.open("x") as f:
        for i, row in enumerate(rows, 1):
            try:
                y = search(p, row)
            except Exception:
                print("failed at", i, row["game"], row["stage"], file=sys.stderr)
                raise
            print(json.dumps(y, separators=(",", ":")), file=f)
            if i % 500 == 0:
                f.flush()
                print(net.stem[:8], i, flush=True)

    # Start a separate process for a systematic sample in reverse order.
    results = output.read_text().splitlines()
    for i in range(len(rows) - 1, -1, -251):
        with start(engine, net) as p:
            assert search(p, rows[i]) == json.loads(results[i])
    print(net.stem[:8], len(rows), "ok", flush=True)


if __name__ == "__main__":
    main(*map(Path, sys.argv[1:]))
