#!/usr/bin/env python3
"""Botの実時間の対局10局の中盤で、駒位置表の補正量を変えた重みを比べる。

使い方（<engine>はminase 3.7.0の実行ファイル、<名前>=<net>は重みの名前とファイル）:
  correction_strength.py scale <補正前のnet> <補正後のnet> <倍率> <出力するnet>
  correction_strength.py choose <engine> <並列数> <探索局面数> <positions.tsv> <名前>=<net> ...
  correction_strength.py value <engine> <並列数> <探索局面数> <choices.tsv> <名前>=<net> ...
  correction_strength.py play <engine> <並列数> <下限> <上限> <games.tsv> <名前>=<net> ...

chooseは<positions.tsv>の列gameとplyが示す局面で各重みに手を選ばせる。`all`を渡すと、21〜188手目から4手ごとに取る。
valueは選ばれた手が分かれた局面で、どの手も全部の重みに評価させる。
playは<games.tsv>の各行の局面から終局まで指し継ぐ。入力の列はpart、game、ply、move、own、opponent、roundで、
plyはその局面で指す手が何手目か、moveは最初に指す手（`-`なら重みownに選ばせる）、
ownとopponentはminase側と相手側の重みの名前である。1手の探索局面数は、<下限>から<上限>までの範囲で無作為に決める。
結果はTSVで標準出力へ書き、評価値と勝敗はminaseから見て表す。
"""

import csv
import random
import struct
import sys
from collections import defaultdict
from pathlib import Path

from probe import DRAW, MAX_PLIES, Engine, in_parallel, last_info, row


def table(path):
    with open(path, encoding="utf-8") as file:
        return list(csv.DictReader(file, delimiter="\t"))


GAMES = {r["game"]: (r["side"], r["moves"].split()) for r in table(Path(__file__).with_name("bot-games.tsv"))}
FIRST_PLY, LAST_PLY, STEP = 21, 188, 4
SECTION = b"COMPRESSED_LEB128"


def scale(before, after, factor, out):
    """補正前の序中盤の点数に、補正量の<倍率>倍（端数は偶数丸め）を足した重みを書く。"""

    def read(path):
        data, at, sections = Path(path).read_bytes(), 16, []
        for _ in range(4):
            size = struct.unpack_from("<I", data, at + 17)[0]
            sections.append(data[at + 21 : at + 21 + size])
            at += 21 + size
        return data[:16], sections, data[at:]

    def decode(section):
        values, value, shift = [], 0, 0
        for byte in section:
            value |= (byte & 127) << shift
            shift += 7
            if byte < 128:
                values.append(value - (1 << shift) if byte & 64 else value)
                value = shift = 0
        return values

    def encode(values):
        section = bytearray()
        for value in values:
            while not -64 <= value <= 63:
                section.append(value & 127 | 128)
                value >>= 7
            section.append(value & 127)
        return bytes(section)

    (header, sections, tail), other = read(before), read(after)
    if (header, sections[:2], sections[3], tail) != (other[0], other[1][:2], other[1][3], other[2]):
        raise ValueError("the networks differ outside the piece-square table")
    table, target = decode(sections[2]), decode(other[1][2])
    if table[1::2] != target[1::2]:
        raise ValueError("the networks differ in the endgame table")
    table[::2] = [a + round((b - a) * float(factor)) for a, b in zip(table[::2], target[::2])]
    sections[2] = encode(table)
    Path(out).write_bytes(header + b"".join(SECTION + struct.pack("<I", len(s)) + s for s in sections) + tail)


class Players:
    """1つの並列処理が使うエンジン。役割ごとに1つ起動し、重みは入れ替えて使う。"""

    def __init__(self, path, nets, hash_mib):
        self.path, self.nets, self.hash_mib = path, dict(n.split("=", 1) for n in nets), hash_mib
        self.engines, self.loaded = {}, {}

    def ready(self, role, net):
        """重み<net>を読み込み、前の局面の記録を消したエンジンを返す。"""
        if role not in self.engines:
            self.engines[role] = Engine(self.path, self.nets[net], Threads=1, USI_Hash=self.hash_mib, **DRAW)
        engine = self.engines[role]
        if self.loaded.get(role, net) != net:
            engine.send(f"setoption name EvalFile value {self.nets[net]}")
            engine.ask("isready", "readyok")
        self.loaded[role] = net
        engine.send("usinewgame")
        return engine

    def quit(self):
        for engine in self.engines.values():
            engine.quit()


def positions(source):
    if source != "all":
        return sorted({(r["game"], int(r["ply"])) for r in table(source)})
    starts = {game: FIRST_PLY + (side == "gote") for game, (side, _) in GAMES.items()}
    return [(g, ply) for g, first in starts.items() for ply in range(first, min(LAST_PLY, len(GAMES[g][1])) + 1, STEP)]


def choose(path, workers, nodes, source, *nets):
    row("game", "ply", "net", "move", "depth", "score", "nodes")

    def work(players, job):
        name, game, ply = job
        players = players or Players(path, nets, 256)
        lines = players.ready("own", name).search(GAMES[game][1][: ply - 1], f"go nodes {nodes}")
        row(game, ply, name, lines[-1].split()[1], *last_info(lines, 1))
        return players

    in_parallel(int(workers), [(n.split("=")[0], *p) for n in nets for p in positions(source)], work)


def value(path, workers, nodes, choices, *nets):
    row("game", "ply", "move", "net", "depth", "score", "nodes")
    moves = defaultdict(set)
    for r in table(choices):
        moves[r["game"], int(r["ply"])].add(r["move"])

    def work(players, job):
        name, (game, ply), move = job
        players = players or Players(path, nets, 256)
        lines = players.ready("own", name).search(GAMES[game][1][: ply - 1] + [move], f"go nodes {nodes}")
        row(game, ply, move, name, *last_info(lines, -1))
        return players

    split = [(p, m) for p, ms in moves.items() if len(ms) > 1 for m in sorted(ms)]
    in_parallel(int(workers), [(n.split("=")[0], *job) for n in nets for job in split], work)


def play(path, workers, low, high, games, *nets):
    columns = ("part", "game", "ply", "move", "own", "opponent", "round")
    row(*columns, "result", "plies")

    def work(players, job):
        part, game, ply, move, own, opponent, number = job
        players = players or Players(path, nets, 32)
        first = int(ply) - 1
        moves = GAMES[game][1][:first] + [move] * (move != "-")
        engines = players.ready("own", own), players.ready("opponent", opponent)
        # 同じ局面、相手、回では、比べる手や重みによらず同じ探索局面数の列を使う。
        limits = random.Random(f"{part}/{game}/{ply}/{opponent}/{number}")
        result = None
        while result is None:
            mine = (len(moves) - first) % 2 == 0
            engine = engines[0 if mine else 1]
            engine.send("position startpos moves " + " ".join(moves))
            status = engine.ask("state", "state")[-1].split(" status ")[1].split()
            if status[0] == "win":
                result = "win" if (status[1] == "white") == bool(first % 2) else "loss"
            elif status[0] == "draw":
                result = "draw"
            elif len(moves) >= MAX_PLIES:
                result = "limit"
            else:
                best = engine.ask(f"go nodes {limits.randint(int(low), int(high))}", "bestmove")[-1].split()[1]
                if best == "resign":
                    result = "loss" if mine else "win"
                else:
                    moves.append(best)
        row(*job, result, len(moves))
        return players

    in_parallel(int(workers), [tuple(r[c] for c in columns) for r in table(games)], work)


if __name__ == "__main__":
    commands = {f.__name__: f for f in (scale, choose, value, play)}
    if len(sys.argv) < 5 or sys.argv[1] not in commands:
        sys.exit(__doc__)
    commands[sys.argv[1]](*sys.argv[2:])
