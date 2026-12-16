"""Replay both sides in order, preserving the game's clocks and the searcher's tables."""
import json
import re
import subprocess
import sys
from contextlib import contextmanager
from pathlib import Path


def read_to(p, prefix):
    out = []
    while True:
        line = p.stdout.readline()
        if not line:
            raise RuntimeError((out[-3:], p.stderr.read()))
        if "error" in line.lower():
            raise RuntimeError(line)
        out.append(line.strip())
        if line.startswith(prefix):
            return out


@contextmanager
def engine(path, net):
    with subprocess.Popen([path, "--protocol", "usi"], stdin=subprocess.PIPE,
                          stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True) as p:
        try:
            print("usi", "setoption name RuleSet value lishogi",
                  "setoption name USI_Hash value 256", "setoption name ResignValue value 99999",
                  f"setoption name EvalFile value {net}", "isready",
                  sep="\n", file=p.stdin, flush=True)
            lines = read_to(p, "readyok")
            assert f"info string network_sha256 {net.stem}" in lines
            assert any(x.startswith("option name Threads type spin default 1 ") for x in lines)
            yield p
        finally:
            if p.poll() is None:
                print("quit", file=p.stdin, flush=True)
            if p.wait(timeout=20) or p.stderr.read():
                raise RuntimeError("engine failed or left unread diagnostics")


def search(p, commands, observed):
    print(*commands, sep="\n", file=p.stdin, flush=True)
    lines = read_to(p, "bestmove ")
    assert lines[0].startswith("state rules L1,L2,P0,P3,R1,E1,E3 ") and lines[0].endswith(" ongoing")
    result = [re.sub(r" nps \d+ time \d+ ", " ", x) for x in lines]
    if not observed:
        return result
    diag = p.stderr.readline().split()
    assert len(diag) == 10 and diag[0] == "diag", diag
    depth, length, window, again, high, carry, needed, saved = map(int, diag[1:9])
    best = lines[-1].split()
    assert len(best) == 2 or (len(best) == 4 and best[2] == "ponder")
    assert lines[-2].startswith("info string stop ")
    principal = [line.split(" pv ")[1].split() for line in lines if line.startswith("info depth ")]
    if depth:
        assert depth == len(principal)
        assert (length, best[1]) == (len(principal[-1]), principal[-1][0])
        assert window == max(1, depth - again - high - carry)
        if len(best) == 4:
            assert best[3] == principal[-1][1]
    observation = dict(depth=depth, length=length, window=window, again=again, high=high,
                       carry=carry, needed=needed, saved=saved, hint=diag[-1], move=best[1],
                       prediction=best[3] if len(best) == 4 else None,
                       stop=lines[-2].split()[-1])
    return result, observation


def cases(pair, side):
    for j, game in enumerate(pair["games"], 1):
        moves = pair["opening"]["moves"].copy()
        clock = dict(black=10000000000, white=10000000000)
        first = True
        for i, turn in enumerate(game["turns"]):
            color = turn["side"]
            if (color == game["candidate_color"]) == (side == "candidate"):
                cmd = ["usinewgame"] if first else []
                first = False
                cmd += ["position startpos moves " + " ".join(moves), "state"]
                b, w = (clock[c] // 1000000 for c in ("black", "white"))
                go = f"go btime {b} wtime {w} binc 100 winc 100 byoyomi 0"
                yield j, i, cmd, go
            used = turn["think_time_ns"]
            assert 0 <= used <= clock[color]
            clock[color] += 100000000 - used
            moves.append(turn["response"]["usi"])


def review(lines, row):
    history = [line for line in lines if line.startswith("info depth ")]
    assert len(history) == row["depth"]
    if len(history) < 2:
        return None
    nodes = [int(line.split(" nodes ")[1].split()[0]) for line in history]
    assert nodes == sorted(nodes) and nodes[-1] > 0
    pvs = [line.split(" pv ")[1].split() for line in history]
    first = row["move"]
    reply, gap = None, None
    for g, pv in enumerate(reversed(pvs[:-1]), 1):
        if len(pv) > 1 and pv[0] == first:
            reply, gap = pv[1], g
            break
    return dict(previous=reply, gap=gap, stable=first == pvs[-2][0],
                nodes=nodes[-1], last=nodes[-1] - nodes[-2])


def main(root, probe, out, start, original=None):
    first = int(start)
    assert first in (1, 9)
    manifest = json.loads((root / "manifest.json").read_text())
    limit = dict(kind="time", base_ms=10000, increment_ms=100, byoyomi_ms=0)
    assert not manifest["ponder"] and manifest["rules_source"] == "lishogi"
    mode = "control" if original is not None else "clocks"
    with out.open("x") as output:
        for side in ("candidate", "baseline"):
            assert manifest[side]["limit"] == limit
            net = Path(dict(manifest[side]["options"])["EvalFile"])
            assert net.stem == manifest[side]["network_sha256"]
            with engine(probe, net) as p:
                for k in range(first, first + 8):
                    pair = json.loads((root / f"pairs/{k:020}.json").read_text())
                    assert pair["pair_number"] == k and pair["category"] is not None
                    data = cases(pair, side)
                    if mode == "control":
                        with engine(original, net) as ref:
                            for j, i, cmd, _ in data:
                                if i // 2 not in (0, 34, 100):
                                    continue
                                commands = cmd + ["go nodes 20000"]
                                actual, row = search(p, commands, True)
                                assert actual == search(ref, commands, False)
                                print(k, j, i, side, "exact", row["depth"], file=output)
                    else:
                        for j, i, cmd, go in data:
                            lines, row = search(p, cmd + [go], True)
                            if first == 9:
                                row["history"] = review(lines, row)
                            print(json.dumps(dict(row, pair=k, game=j, turn=i, side=side),
                                             separators=(",", ":")), file=output)
                    output.flush()
                    print(mode, side, k, flush=True)


if __name__ == "__main__":
    main(*map(Path, sys.argv[1:4]), *sys.argv[4:])
