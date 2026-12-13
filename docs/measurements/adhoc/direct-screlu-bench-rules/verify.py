"""Identify the rule set actually used on the 15 positions by matching individual searches."""
from contextlib import contextmanager
import json
from pathlib import Path
import re
import subprocess
import sys


def until(p, prefix):
    lines = []
    while True:
        l = p.stdout.readline()
        if not l or "error" in l.lower():
            raise RuntimeError((prefix, l, lines[-3:]))
        lines.append(l.strip())
        if l.startswith(prefix):
            return lines


@contextmanager
def start(exe, net, rule):
    with subprocess.Popen([exe, "--protocol", "usi"], text=True, stdin=subprocess.PIPE,
                          stdout=subprocess.PIPE) as p:
        try:
            print("usi", f"setoption name RuleSet value {rule}",
                  f"setoption name EvalFile value {net}", "setoption name Threads value 1",
                  "setoption name USI_Hash value 256", "setoption name ResignValue value 99999",
                  "isready", sep="\n", file=p.stdin, flush=True)
            assert f"info string network_sha256 {net.stem}" in until(p, "readyok")
            yield p
        finally:
            if p.poll() is None:
                print("quit", file=p.stdin, flush=True)
            if p.wait(timeout=20):
                raise RuntimeError(p.returncode)


def bench(exe, net, rule, depth, workers):
    with start(exe, net, rule) as p:
        print(f"bench depth {depth} threads {workers}", file=p.stdin, flush=True)
        lines = until(p, "info string summary:")
        rows = {}
        elapsed = []
        for l in lines:
            if not l.startswith("info string position="):
                continue
            items = dict(part.split("=") for part in l.split()[2:])
            name = items["position"]
            assert name not in rows
            rows[name] = [int(items["depth"]), int(items["nodes"]),
                          items["best"], int(items["score"])]
            elapsed.append(float(items["elapsed"].removesuffix("s")))
        assert len(rows) == 15
        m = re.fullmatch(r"info string summary: positions=15 depth=(\d+) nodes=(\d+) "
                         r"elapsed=([\d.]+)s nps=(\d+)", lines[-1])
        assert m and int(m[1]) == min(r[0] for r in rows.values())
        assert int(m[2]) == sum(r[1] for r in rows.values())
        assert abs(float(m[3]) - sum(elapsed)) <= 0.0000081
        return rows, [float(m[3]), int(m[4])]


def usi_score(x):
    if abs(x) < 30000 - 256:
        return f"cp {x}"
    n = max(0, 30000 - abs(x) - 2)
    if x < 0:
        return f"mate -{n}"
    return f"mate {n}" if n else "mate +0"


def verify(exe, net, rule, depth, expected, positions):
    canonical = {"JCSA": "L0,P0,R1,E0", "lishogi": "L1,L2,P0,P3,R1,E1,E3"}[rule]
    assert list(positions) == list(expected)
    with start(exe, net, rule) as p:
        for label, pos in positions.items():
            print("usinewgame", f"position sfen {pos} - 1", "state", f"go depth {depth}",
                  sep="\n", file=p.stdin, flush=True)
            lines = until(p, "bestmove ")
            assert lines[0] == f"state rules {canonical} board {pos} status ongoing"
            last = [l for l in lines if l.startswith("info depth ")][-1]
            r = re.fullmatch(r"info depth (\d+) score ((?:cp|mate) [+-]?\d+) nodes (\d+) "
                             r"nps \d+ time \d+ pv (\S+).*", last)
            assert r and lines[-1].split()[1] == r[4]
            d, nodes, mv, score = expected[label]
            actual = [int(r[1]), int(r[3]), r[4], r[2]]
            assert actual == [d, nodes, mv, usi_score(score)], (net, rule, label, actual, expected[label])


def main(source, normal, modified, old, simple, gen3, v260, corrected, out, *limits):
    table = source.read_text().split("const BENCH_POSITIONS:")[1].split("];")[0]
    positions = dict(re.findall(r'name: "([^"]+)",\s+sfen: "([^"]+)",', table))
    assert len(positions) == 15
    trials = [(simple, 12), (gen3, 12)]
    trials += [(net, depth) for depth in (15, 16) for net in (gen3, v260, corrected)]
    if limits:
        assert len(limits) == 1
        trials = [(corrected, int(limits[0]))]
    with out.open("x") as dest:
        for net, depth in trials:
            fixed, _ = bench(normal, net, "JCSA", depth, 1)
            advertised, _ = bench(normal, net, "lishogi", depth, 1)
            assert fixed == advertised
            if net in (simple, gen3) and depth in (12, 15):
                before, _ = bench(old, net, "lishogi", depth, 1)
                assert before == fixed
            lishogi, _ = bench(modified, net, "lishogi", depth, 1)
            verify(normal, net, "JCSA", depth, fixed, positions)
            verify(normal, net, "lishogi", depth, lishogi, positions)
            print(json.dumps(dict(network=net.stem, depth=depth, JCSA=fixed, lishogi=lishogi)),
                  file=dest, flush=True)
            print(net.stem[:8], depth, sum(fixed[k] != lishogi[k] for k in fixed), flush=True)


if __name__ == "__main__":
    main(*map(Path, sys.argv[1:10]), *sys.argv[10:])
