#!/usr/bin/env python3
"""1局面を `go mate` で解き、段階の行、統計の行、および標準エラーの計測行を表示する（採否に使わない下調べ用）。"""

import argparse
import json
import subprocess
import sys
import time

parser = argparse.ArgumentParser()
parser.add_argument("--engine", required=True)
parser.add_argument("--core", required=True)
parser.add_argument("--hash", type=int, required=True)
parser.add_argument("--goal", required=True)
parser.add_argument("--go", required=True)
parser.add_argument("--matenro-json", required=True)
parser.add_argument("--eval-file", required=True)
args = parser.parse_args()

sfen = json.load(open(args.matenro_json))["sfen"]
proc = subprocess.Popen(
    ["taskset", "-c", args.core, args.engine, "--protocol", "usi"],
    stdin=subprocess.PIPE,
    stdout=subprocess.PIPE,
    text=True,
    bufsize=1,
)


def send(line: str) -> None:
    proc.stdin.write(line + "\n")
    proc.stdin.flush()


def read_until(prefix: str) -> None:
    while True:
        line = proc.stdout.readline()
        if not line:
            sys.exit("engine exited")
        line = line.rstrip()
        if line.startswith("info string mate-") or line.startswith("checkmate"):
            shown = line if len(line) < 400 else line[:400] + " ..."
            print(f"[{time.strftime('%H:%M:%S')}] {shown}", flush=True)
        if line == prefix or line.startswith(prefix + " "):
            return


send("usi")
read_until("usiok")
send("setoption name RuleSet value JCSA")
send("setoption name USI_Hash value 1")
send(f"setoption name EvalFile value {args.eval_file}")
send(f"setoption name MateGoal value {args.goal}")
send("isready")
read_until("readyok")
send(f"setoption name USI_Hash value {args.hash}")
send("usinewgame")
send(f"position sfen {sfen}")
send(args.go)
read_until("checkmate")
send("quit")
proc.wait(timeout=60)
