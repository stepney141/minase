"""Observe the results available when a search team has stopped."""
from pathlib import Path
import json
import runpy
import signal
import subprocess
import sys
from time import monotonic_ns


def timeout(signum, frame):
    raise TimeoutError("timeout waiting for the engine")


def receive(engine, commands, prefix):
    signal.alarm(60)
    engine.stdin.write("\n".join(commands) + "\n")
    engine.stdin.flush()
    lines = []
    for s in engine.stdout:
        lines.append(s.rstrip())
        if "error" in s.lower():
            raise RuntimeError(s)
        if s.startswith(prefix):
            signal.alarm(0)
            return lines
    raise RuntimeError(("unexpected engine exit", lines[-3:]))


def workers(engine, limit, result):
    signal.alarm(20)
    team = []
    for _ in range(limit):
        tag, duration, nodes, index, selected, count, depth, score, partial, move = (
            engine.stderr.readline().split()
        )
        if tag != "worker" or selected not in {"0", "1"}:
            raise ValueError(tag)
        team.append(dict(time=int(duration), total=int(nodes), index=int(index),
                         selected=selected == "1", nodes=int(count), depth=int(depth),
                         score=int(score), partial=None if partial == "-" else int(partial),
                         move=move))
    signal.alarm(0)
    team.sort(key=lambda w: w["index"])
    picked, = [w for w in team if w["selected"]]
    if ([w["index"] for w in team] != list(range(limit))
            or len({w["time"] for w in team}) != 1
            or {w["total"] for w in team} != {sum(w["nodes"] for w in team)}
            or picked["move"] != result[-1].split()[1] or picked["depth"] == 0):
        raise ValueError((team, result[-2:]))
    return team


def run(exe, net, threads, cases, repetition):
    engine = subprocess.Popen([exe, "--protocol", "usi"], stdin=subprocess.PIPE,
                              stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True)
    try:
        receive(engine, ["usi"], "usiok")
        options = ["setoption name RuleSet value lishogi", f"setoption name Threads value {threads}",
                   "setoption name USI_Hash value 2048", "setoption name ResignValue value 99999",
                   f"setoption name EvalFile value {net}", "isready"]
        ready = receive(engine, options, "readyok")
        if f"info string network_sha256 {net.stem}" not in ready:
            raise ValueError(ready)
        for coords, moves in cases:
            receive(engine, ["usinewgame", "position startpos moves " + " ".join(moves),
                             "state"], "state rules ")
            start = monotonic_ns()
            out = receive(engine, ["go movetime 400"], "bestmove ")
            wall = monotonic_ns() - start
            if out[-2] not in ("info string stop hard", "info string stop soft"):
                raise ValueError(out[-3:])
            team = workers(engine, threads, out)
            yield dict(coords=coords, network=net.stem, repetition=repetition, threads=threads,
                       wall=wall, reason=out[-2].split()[-1], move=out[-1].split()[1], team=team)
        engine.stdin.write("quit\n")
        engine.stdin.flush()
        if engine.wait(timeout=30) or engine.stdout.read() or engine.stderr.read():
            raise RuntimeError("unexpected engine output on exit")
    finally:
        signal.alarm(0)
        if engine.poll() is None:
            engine.kill()
            engine.wait()


def main(exe, gen3, corrected, inputs):
    signal.signal(signal.SIGALRM, timeout)
    cases = list(runpy.run_path(inputs)["cases"]())
    order = [(Path(n), t) for n, t in [
        (gen3, 1), (corrected, 4), (gen3, 12), (corrected, 12), (gen3, 4), (corrected, 1)
    ]]
    for repetition in (1, 2):
        for net, threads in order:
            for row in run(exe, net, threads, cases, repetition):
                print(json.dumps(row), flush=True)
        order.reverse()
        cases.reverse()


if __name__ == "__main__":
    main(*sys.argv[1:])
