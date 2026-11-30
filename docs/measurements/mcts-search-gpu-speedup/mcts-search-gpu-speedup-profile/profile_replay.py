#!/usr/bin/env python3
"""保存済みの対局記録を1手ずつUSIで指し直し、MCTSの`movestats profile`行を集める。

2つの使い方がある。

- `clock`: 記録された対局の一方の手番だけを、記録の時計（基本時間から思考時間を引き、加算を足す）
  で`go btime/wtime/binc/winc`として探索させ、手は記録どおりに進める。探索木の持ち越しは対局と同じく
  2手ごとに起きる。
- `nodes`: 記録の指定した手数の局面を、毎回`usinewgame`で木を捨ててから`go nodes N`で探索させる。

出力はJSONLで、1行が1回の探索である。
"""

from __future__ import annotations

import argparse
import json
import subprocess
import sys
import time
from pathlib import Path


def parse_fields(tokens: list[str]) -> dict[str, str]:
    return {tokens[i]: tokens[i + 1] for i in range(0, len(tokens) - 1, 2)}


class Engine:
    def __init__(self, binary: Path, options: list[tuple[str, str]]) -> None:
        self.proc = subprocess.Popen(
            [str(binary), "--protocol", "usi", "--search", "mcts"],
            stdin=subprocess.PIPE,
            stdout=subprocess.PIPE,
            text=True,
            bufsize=1,
        )
        self.send("usi")
        self.wait_for("usiok")
        for name, value in options:
            self.send(f"setoption name {name} value {value}")
        self.send("isready")
        self.wait_for("readyok")

    def send(self, line: str) -> None:
        assert self.proc.stdin is not None
        self.proc.stdin.write(line + "\n")
        self.proc.stdin.flush()

    def wait_for(self, prefix: str) -> list[str]:
        assert self.proc.stdout is not None
        lines = []
        for line in self.proc.stdout:
            line = line.rstrip("\n")
            lines.append(line)
            if line.startswith("info string error"):
                raise RuntimeError(line)
            if line.startswith(prefix):
                return lines
        raise RuntimeError(f"engine exited before {prefix}: {lines[-5:]}")

    def search(self, moves: list[str], go: str) -> dict[str, object]:
        position = "position startpos" + (" moves " + " ".join(moves) if moves else "")
        self.send(position)
        started = time.monotonic()
        self.send(go)
        lines = self.wait_for("bestmove")
        wall_ms = (time.monotonic() - started) * 1000
        result: dict[str, object] = {"go": go, "bestmove": lines[-1].split()[1], "wall_ms": wall_ms}
        for line in lines:
            if line.startswith("info string movestats root "):
                result["root"] = parse_fields(line.split()[4:])
            elif line.startswith("info string movestats profile "):
                result["profile"] = parse_fields(line.split()[4:])
        if "profile" not in result:
            raise RuntimeError("no movestats profile line")
        return result

    def close(self) -> None:
        self.send("quit")
        self.proc.wait(timeout=60)


def load_game(record: Path, pair: int, game: int) -> tuple[list[str], dict]:
    data = json.loads((record / "pairs" / f"{pair:020d}.json").read_text())
    return data["opening"]["moves"], data["games"][game]


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--minase", type=Path, required=True)
    parser.add_argument("--net", required=True)
    parser.add_argument("--cp-per-logit", required=True)
    parser.add_argument("--rules", required=True)
    parser.add_argument("--batch-size", type=int, required=True)
    parser.add_argument("--option", action="append", default=[], help="NAME=VALUE")
    parser.add_argument("--record", type=Path, required=True, help="data/matches/<run>")
    parser.add_argument("--pair", type=int, action="append", required=True)
    parser.add_argument("--game", type=int, default=0)
    parser.add_argument("--mode", choices=("clock", "nodes"), required=True)
    parser.add_argument("--side", choices=("black", "white"), default="black")
    parser.add_argument("--nodes", type=int)
    parser.add_argument("--plies", default="40,120,240", help="nodes mode: comma-separated plies")
    parser.add_argument("--max-ply", type=int, default=100000)
    parser.add_argument("--base-ms", type=int, default=10000)
    parser.add_argument("--inc-ms", type=int, default=100)
    parser.add_argument("--byoyomi-ms", type=int, help="clock mode: send byoyomi instead of base and increment")
    parser.add_argument("--out", type=Path, required=True)
    args = parser.parse_args()
    options = [
        ("RuleSet", args.rules),
        ("NnModel", args.net),
        ("NnCpPerLogit", args.cp_per_logit),
        ("NnBatchSize", str(args.batch_size)),
        ("VerboseMoveStats", "true"),
    ] + [tuple(option.split("=", 1)) for option in args.option]
    with args.out.open("w") as out:
        for pair in args.pair:
            opening, game = load_game(args.record, pair, args.game)
            moves = list(opening)
            turns = game["turns"]
            engine = Engine(args.minase, options)
            try:
                engine.send("usinewgame")
                if args.mode == "clock":
                    clock = {"black": args.base_ms, "white": args.base_ms}
                    for ply, turn in enumerate(turns[: args.max_ply]):
                        side = turn["side"]
                        if side == args.side:
                            if args.byoyomi_ms is None:
                                go = (
                                    f"go btime {clock['black']} wtime {clock['white']}"
                                    f" binc {args.inc_ms} winc {args.inc_ms}"
                                )
                            else:
                                go = f"go btime 0 wtime 0 byoyomi {args.byoyomi_ms}"
                            result = engine.search(moves, go)
                            result.update(pair=pair, ply=ply, side=side)
                            out.write(json.dumps(result) + "\n")
                            out.flush()
                        clock[side] += args.inc_ms - turn["think_time_ns"] // 1_000_000
                        response = turn["response"]
                        if response.get("kind") != "move":
                            break
                        moves.append(response["usi"])
                else:
                    if args.nodes is None:
                        parser.error("--nodes is required in nodes mode")
                    for ply in (int(value) for value in args.plies.split(",")):
                        if ply > len(turns):
                            continue
                        prefix = moves + [t["response"]["usi"] for t in turns[:ply]]
                        engine.send("usinewgame")
                        result = engine.search(prefix, f"go nodes {args.nodes}")
                        result.update(pair=pair, ply=ply)
                        out.write(json.dumps(result) + "\n")
                        out.flush()
            finally:
                engine.close()
    return 0


if __name__ == "__main__":
    sys.exit(main())
