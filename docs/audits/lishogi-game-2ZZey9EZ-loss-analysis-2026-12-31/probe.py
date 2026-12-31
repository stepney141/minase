#!/usr/bin/env python3
"""対局2ZZey9EZの局面をminase 3.7.0で調べ、結果をTSVで標準出力へ書く。

使い方（<engine>はminaseの実行ファイル、<net>は評価関数の重みファイル）:
  probe.py <engine> rescan <net> <最初の手数> <最後の手数> <思考時間ms> <スレッド数> <置換表MiB> <並列数>
  probe.py <engine> nets <探索局面数> <局面>,<局面>,... <名前>=<net> ...
  probe.py <engine> correction <補正前のnet> <補正後のnet> <局面> ...
  probe.py <engine> selfplay <名前>=<net> <局数> <並列数> <局面> ...
  probe.py <engine> replay <net> <回数> <並列数> <1手の思考時間ms>

<局面>は初期配置から進める手数で、`451+3b2a`のように書くと、その後に指す手を加える。
評価値はすべて後手（minase）から見た値である。
replayには、worker-log.patchを当ててビルドした実行ファイルを渡す。
"""

import queue
import random
import re
import subprocess
import sys
import time
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

MOVES = Path(__file__).with_name("moves.txt").read_text().split()
DRAW = {"DrawValueBlack": -1, "DrawValueWhite": -1}
INFO = re.compile(r"info depth (\d+) score (cp|mate) (-?\d+)( lowerbound| upperbound)? nodes (\d+) nps \d+ time (\d+) pv (\S+)")
WINDOW = re.compile(r"WLOG w=(\d+) it=(\d+) wd=(\d+) a=(-?\d+) b=(-?\d+) mv=(\S+) s=(-?\d+) n=\d+ t=(\d+) (LOW|HIGH|IN)")
# 対局のログにある、446手目から後の先読み（手番の手数: 予想した応手、先読みを止めるまでのms）。どれも外れた。
PONDER = {448: ("5l6k", 7349), 450: ("5l6k", 9229), 452: ("5l6k", 6188), 454: ("3e2d+", 7638)}
NODES = (120_000, 240_000)
MAX_PLIES = 1200
# 駒種の番号順のSFENの文字と、成っていない駒の状態番号（crates/minase/src/eval/features.rsのpiece_state）。
KINDS = "PILAMVBRHDQKEFTCSGOXN"
STATES = {k: KINDS.index(k) for k in "QKN"} | {k: 29 + i for i, k in enumerate(k for k in KINDS if k not in "QKN")}


class Engine:
    def __init__(self, path, net, **options):
        self.process = subprocess.Popen(
            [path, "--protocol", "usi"], stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True, bufsize=1
        )
        self.ask("usi", "usiok")
        for name, value in {"RuleSet": "lishogi", "EvalFile": net, **options}.items():
            self.send(f"setoption name {name} value {value}")
        self.ask("isready", "readyok")

    def send(self, line):
        self.process.stdin.write(line + "\n")
        self.process.stdin.flush()

    def ask(self, command, last):
        self.send(command)
        lines = []
        while not lines or not lines[-1].startswith(last):
            line = self.process.stdout.readline()
            if not line or line.startswith("info string error"):
                raise RuntimeError(f"{command}: {line or 'engine exited'}")
            lines.append(line.rstrip("\n"))
        return lines

    def search(self, moves, go):
        self.send("position startpos moves " + " ".join(moves))
        return self.ask(go, "bestmove")

    def static(self, position):
        self.send("position " + position)
        words = (line.split() for line in self.ask("eval", "info string end"))
        return {w[2]: int(w[3]) for w in words if len(w) == 4 and w[2] in ("evaluation", "linear", "nonlinear")}

    def quit(self):
        self.send("quit")
        self.process.wait(10)


def row(*values):
    print(*values, sep="\t", flush=True)


def moves_to(position):
    plies, *extra = position.split("+", 1)
    return MOVES[: int(plies)] + extra


def white(moves):
    """手番側から見た値を後手から見た値へ直す符号。"""
    return 1 if len(moves) % 2 else -1


def last_info(lines, sign):
    """最後に完了した反復の深さ、評価値、探索局面数。"""
    depth, kind, score, _, nodes, _, _ = [m.groups() for m in map(INFO.match, lines) if m and not m[4]][-1]
    return depth, f"{'mate' if kind == 'mate' else ''}{sign * int(score)}", nodes


def in_parallel(workers, jobs, work):
    pending = queue.SimpleQueue()
    for job in jobs:
        pending.put(job)

    def run():
        engine = None
        while True:
            try:
                job = pending.get_nowait()
            except queue.Empty:
                break
            engine = work(engine, job)
        if engine:
            engine.quit()

    with ThreadPoolExecutor(workers) as pool:
        for future in [pool.submit(run) for _ in range(workers)]:
            future.result()


def rescan(path, net, first, last, movetime, threads, hash_mib, workers):
    row("ply", "played", "best", "depth", "score", "nodes")

    def work(engine, ply):
        engine = engine or Engine(path, net, Threads=threads, USI_Hash=hash_mib, **DRAW)
        moves = MOVES[: ply - 1]
        engine.send("usinewgame")
        lines = engine.search(moves, f"go movetime {movetime}")
        played = MOVES[ply - 1] if ply <= len(MOVES) else "-"
        row(ply, played, lines[-1].split()[1], *last_info(lines, white(moves)))
        return engine

    in_parallel(int(workers), range(int(first), int(last) + 1), work)


def nets(path, nodes, positions, *named):
    row("position", "net", "static", "search", "depth", "best")
    for name, net in (item.split("=", 1) for item in named):
        engine = Engine(path, net, Threads=1, USI_Hash=512)
        for position in positions.split(","):
            moves = moves_to(position)
            static = engine.static("startpos moves " + " ".join(moves))["evaluation"]
            engine.send("usinewgame")
            lines = engine.search(moves, f"go nodes {nodes}")
            depth, score, _ = last_info(lines, white(moves))
            row(position, name, white(moves) * static, score, depth, lines[-1].split()[1])
        engine.quit()


def linear_table(path):
    """DSA1形式の重みファイルから、駒位置表の（序中盤、終盤）の組を特徴番号の順に読む。"""
    data, offset, values = Path(path).read_bytes(), 16, []
    if data[:4] != b"DSA1":
        raise ValueError(f"{path} is not a DSA1 file")
    for _ in range(3):  # 第1層のバイアス、第1層の重み、駒位置表の順に、識別子17バイトと長さ4バイトが付いて並ぶ
        size = int.from_bytes(data[offset + 17 : offset + 21], "little")
        section = data[offset + 21 : offset + 21 + size]
        offset += 21 + size
    value = shift = 0
    for byte in section:
        value |= (byte & 127) << shift
        shift += 7
        if byte < 128:
            values.append(value - (1 << shift) if byte & 64 else value)
            value = shift = 0
    return list(zip(values[0::2], values[1::2], strict=True))


def correction(path, before, after, *positions):
    """2つの重みの駒位置表の差を、盤上の駒ごとの寄与に分ける。成駒のない後手番の局面だけを扱う。

    q=min(盤上の駒数−2, 90)として、線形項は（q×序中盤＋(90−q)×終盤）/720の和を整数に切り捨てたものである。
    読み取りの誤りを防ぐため、どちらの重みでもエンジンの線形項と一致することを確かめる。
    """
    row("position", "square", "piece", "correction")
    tables = [linear_table(net) for net in (before, after)]
    engines = [Engine(path, net, Threads=1, USI_Hash=16) for net in (before, after)]
    for position in positions:
        moves = " ".join(moves_to(position))
        engines[0].send("position startpos moves " + moves)
        board, side, *_ = next(l for l in engines[0].ask("d", "rights-zobrist") if l.startswith("sfen ")).split()[1:]
        pieces = []
        for rank, text in enumerate(board.split("/")):
            file = 12
            for token in re.findall(r"\d+|\+?[A-Za-z]", text):
                if token.isdigit():
                    file -= int(token)
                else:
                    feature = (47 * token.isupper() + STATES[token.upper()]) * 144 + 12 * rank + 12 - file
                    pieces.append((f"{file}{'abcdefghijkl'[rank]}", token, feature))
                    file -= 1
        q = min(len(pieces) - 2, 90)
        parts = [[(q * table[f][0] + (90 - q) * table[f][1]) / 720 for *_, f in pieces] for table in tables]
        for engine, part in zip(engines, parts):
            linear = engine.static("startpos moves " + moves)["linear"]
            if side != "w" or int(sum(part)) != linear:
                raise RuntimeError(f"position {position}: computed {sum(part)}, engine {linear}")
        for (square, piece, _), old, new in zip(pieces, *parts):
            row(position, square, piece, f"{new - old:.2f}")
    for engine in engines:
        engine.quit()


def selfplay(path, named, games, workers, *starts):
    name, net = named.split("=", 1)
    row("net", "start", "game", "result", "plies")

    def work(engine, job):
        game, start = job
        engine = engine or Engine(path, net, Threads=1, USI_Hash=96, **DRAW)
        limits, moves, result = random.Random(f"{start}/{game}"), moves_to(start), None
        engine.send("usinewgame")
        while result is None:
            engine.send("position startpos moves " + " ".join(moves))
            status = engine.ask("state", "state")[-1].split(" status ")[1]
            if status != "ongoing":
                result = "draw" if status.startswith("draw") else status.split()[1]
            elif len(moves) >= MAX_PLIES:
                result = "limit"
            else:
                move = engine.ask(f"go nodes {limits.randint(*NODES)}", "bestmove")[-1].split()[1]
                if move == "resign":
                    result = "black" if len(moves) % 2 else "white"
                else:
                    moves.append(move)
        row(name, start, game, result, len(moves))
        return engine

    in_parallel(int(workers), [(game, start) for game in range(int(games)) for start in starts], work)


def replay(path, net, runs, workers, own_ms):
    """446手目から454手目までを、対局と同じ局面と先読みの順に探索し直す。"""
    row("run", "ply", "move", "depth", "score", "nodes", "workers")
    clock = f"btime 10000 wtime 0 byoyomi {int(own_ms) + 3000}"

    def work(engine, run):
        engine = engine or Engine(path, net, Threads=6, USI_Hash=2048, ByoyomiMargin=3000, **DRAW)
        engine.send("usinewgame")
        for ply in range(446, 455, 2):
            if ply in PONDER:
                reply, duration = PONDER[ply]
                engine.send("position startpos moves " + " ".join([*MOVES[: ply - 2], reply]))
                engine.send(f"go ponder {clock}")
                time.sleep(duration / 1000 * int(own_ms) / 7000)
                engine.ask("stop", "bestmove")
            lines = engine.search(MOVES[: ply - 1], f"go {clock}")
            row(run, ply, lines[-1].split()[1], *last_info(lines, 1), worker_results(lines) if ply == 454 else "")
        return engine

    in_parallel(int(workers), range(int(runs)), work)


def worker_results(lines):
    """各ワーカーが最後に完了した反復。末尾は、その手の値が後の窓で下がったか（自分の窓、全ワーカーの窓）。"""
    windows = []
    for match in filter(None, map(WINDOW.search, lines)):
        worker, iteration, depth, _, beta, move, score, at, bound = match.groups()
        windows.append((int(worker), int(iteration), int(depth), int(beta), move, int(score), int(at), bound))
    results = []
    for worker in sorted({w[0] for w in windows}):
        _, iteration, depth, _, move, score, at, _ = [w for w in windows if w[0] == worker and w[7] == "IN"][-1]
        lows = [w for w in windows if w[7] == "LOW" and w[4] == move]
        own = any(w[0] == worker and w[1] > iteration for w in lows)
        anyone = any(w[6] > at and w[2] >= depth and w[3] <= score for w in lows)
        results.append(f"{worker}:{iteration}:{depth}:{move}:{score}:{at}:{int(own)}:{int(anyone)}")
    return " ".join(results)


if __name__ == "__main__":
    commands = {f.__name__: f for f in (rescan, nets, correction, selfplay, replay)}
    if len(sys.argv) < 4 or sys.argv[2] not in commands:
        sys.exit(__doc__)
    commands[sys.argv[2]](sys.argv[1], *sys.argv[3:])
