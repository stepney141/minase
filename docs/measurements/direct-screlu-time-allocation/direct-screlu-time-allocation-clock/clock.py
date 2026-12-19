"""時間配分の候補と基準を、同じ4,096手の対局と8通りの時計で検査する。"""

import argparse
import gc
import hashlib
import json
import statistics
import subprocess
from contextlib import contextmanager
from pathlib import Path
from time import perf_counter_ns

GAME = "74602d76cd88ef09418f10b753a6c2eb2323368a463b618cdd01dbb63fbca76c"
H = "546d2085eeadd7bf54f4e2d3dbe777cdbf6e77698ce3187377b17a2cf3f483c7"
MODEL = "1c3c0589885b65b38f1fb37bd219b41e552a178d2862f7218b4338816f4c0a37"
PLIES = (0, 100, 300, 400)


def checksum(path, expected):
    with path.open("rb") as source:
        if hashlib.file_digest(source, "sha256").hexdigest() != expected:
            raise ValueError(path)


def sequence(path):
    checksum(path, GAME)
    pair = json.loads(path.read_bytes())
    result = pair["opening"]["moves"] + [
        turn["response"]["usi"] for turn in pair["games"][1]["turns"]
    ]
    if len(result) != 4096:
        raise ValueError(len(result))
    return result


def send(proc, command):
    proc.stdin.write(command)
    proc.stdin.flush()


def receive(proc, prefix):
    lines = []
    while True:
        raw = proc.stdout.readline()
        if not raw or b"error:" in raw:
            raise RuntimeError((lines[-3:], raw))
        line = raw.decode("utf-8").rstrip()
        lines.append(line)
        if line.startswith(prefix):
            return lines


@contextmanager
def engine(binary, method, nnue, model):
    args = [binary, "--protocol", "usi"]
    options = {"RuleSet": "lishogi", "Threads": 1, "USI_Hash": 256, "ResignValue": 99999}
    if method == "mcts":
        args += ["--search", "mcts"]
        options.update(
            NnBackend="tensorrt", NnModel=model, NnCpPerLogit="1072.6529541015625", NnBatchSize=16
        )
        digest = MODEL
    elif method == "ab":
        options.update(EvalFile=nnue)
        digest = H
    else:
        raise ValueError(method)
    with subprocess.Popen(args, stdin=subprocess.PIPE, stdout=subprocess.PIPE) as proc:
        try:
            send(proc, b"usi\n")
            receive(proc, "usiok")
            for key, value in options.items():
                send(proc, f"setoption name {key} value {value}\n".encode())
            send(proc, b"isready\n")
            ready = receive(proc, "readyok")
            if f"info string network_sha256 {digest}" not in ready:
                raise ValueError(ready)
            yield proc
            send(proc, b"quit\n")
            if proc.wait(timeout=30) != 0:
                raise RuntimeError(proc.returncode)
        finally:
            if proc.poll() is None:
                proc.kill()


def position(moves, ply):
    prefix = "position startpos"
    if ply:
        prefix += " moves " + " ".join(moves[:ply])
    return (prefix + "\n").encode()


def sample(proc, moves, ply, go):
    request = position(moves, ply) + (go + "\n").encode()
    start = perf_counter_ns()
    send(proc, request)
    lines = receive(proc, "bestmove ")
    elapsed = perf_counter_ns() - start
    reply = lines[-1].split()
    if not (len(reply) == 2 or len(reply) == 4 and reply[2] == "ponder"):
        raise ValueError(reply)
    if len(lines) < 2 or not lines[-2].startswith("info string stop "):
        raise ValueError((ply, go, lines[-4:]))
    return {"ply": ply, "elapsed_ns": elapsed, "move": reply[1], "reason": lines[-2].split()[-1]}


def clocks():
    for name, initial, inc in (("stc", 10000, 100), ("ltc", 60000, 200)):
        for mode, b, w in (
            ("full", initial, initial),
            ("short", inc, inc),
            ("behind", inc, initial),
        ):
            yield f"{name}-{mode}", f"go btime {b} wtime {w} binc {inc} winc {inc}", b
    for remaining in (10000, 0):
        yield (
            f"byoyomi-{remaining}",
            f"go btime {remaining} wtime {remaining} byoyomi 1000",
            remaining + 1000,
        )


def new_game(proc):
    # usinewgame に応答はない。探索表の初期化が終わってから position の計時を始める。
    send(proc, b"usinewgame\nisready\n")
    receive(proc, "readyok")


def run(binary, nnue, model, moves):
    samples = {}
    with engine(binary, "ab", nnue, model) as proc:
        new_game(proc)
        samples["fixed"] = [sample(proc, moves, ply, "go nodes 1") for ply in range(len(moves) + 1)]
    for method in ("ab", "mcts"):
        samples[method] = {}
        with engine(binary, method, nnue, model) as proc:
            for name, go, _ in clocks():
                new_game(proc)
                samples[method][name] = [sample(proc, moves, ply, go) for ply in PLIES]
                send(proc, b"gameover\n")
    return samples


def check(binary, nnue, model, moves, both):
    failures = []
    rights = [set() for _ in range(len(moves) + 1)]
    with engine(binary, "ab", nnue, model) as proc:
        new_game(proc)
        for ply, legal in enumerate(rights):
            send(proc, position(moves, ply) + b"moves\n")
            legal.update(receive(proc, "moves")[-1].split()[1:])
            if not legal or ply < len(moves) and moves[ply] not in legal:
                raise ValueError((ply, sorted(legal)))
    for side, data in both.items():
        fixed = data["fixed"]
        if [row["ply"] for row in fixed] != list(range(len(rights))):
            raise ValueError(side)
        times = [row["elapsed_ns"] for row in fixed]
        print(
            side,
            "fixed (ns)",
            "max",
            max(times),
            "at",
            times.index(max(times)),
            "first",
            times[0],
            "last 100 median",
            statistics.median(times[-100:]),
            "last 100 max",
            max(times[-100:]),
        )
        for row in fixed:
            if row["elapsed_ns"] >= 30_000_000 or row["move"] not in rights[row["ply"]]:
                failures.append((side, "fixed", row))
        for method in ("ab", "mcts"):
            for name, go, limit_ms in clocks():
                rows = data[method][name]
                if tuple(row["ply"] for row in rows) != PLIES:
                    raise ValueError((side, method, name))
                print(
                    side,
                    method,
                    name,
                    "limit (ms)",
                    limit_ms,
                    "elapsed (ns)",
                    [row["elapsed_ns"] for row in rows],
                )
                for row in rows:
                    if (
                        row["elapsed_ns"] > limit_ms * 1_000_000
                        or row["move"] not in rights[row["ply"]]
                    ):
                        failures.append((side, method, go, row))
    if failures:
        raise RuntimeError((len(failures), failures[:20]))


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    for name in ("baseline", "candidate", "nnue", "model", "pair", "out"):
        parser.add_argument("--" + name, required=True, type=Path)
    args = parser.parse_args()
    if any(ply % 2 for ply in PLIES):
        raise ValueError("the clock checks require black to move")
    checksum(args.nnue, H)
    checksum(args.model, MODEL)
    moves = sequence(args.pair)
    engines = {"baseline": args.baseline, "candidate": args.candidate}
    gc.disable()
    with args.out.open("x", encoding="utf-8") as stream:
        both = {}
        for name, binary in engines.items():
            print(name, hashlib.sha256(binary.read_bytes()).hexdigest(), flush=True)
            data = run(binary, args.nnue, args.model, moves)
            stream.write(json.dumps({name: data}, separators=(",", ":")) + "\n")
            stream.flush()
            both[name] = data
    check(args.baseline, args.nnue, args.model, moves, both)


if __name__ == "__main__":
    main()
