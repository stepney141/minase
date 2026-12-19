"""Alternate the reference and key-first prototype on bench and on two recorded games."""
from hashlib import sha256
import json
from math import exp, log, sqrt
import os
from pathlib import Path
import re
from select import select
from statistics import mean, stdev
import subprocess
import sys
from tempfile import TemporaryDirectory

EVENTS = ("cycles", "instructions", "br_misp_retired.cond")
ROUNDS = 10
HANDS = 150


def read_to(proc, prefix):
    lines = []
    for line in proc.stdout:
        if "error" in line.lower():
            raise ValueError(line)
        lines.append(line.rstrip())
        if line.startswith(prefix):
            return lines
    raise ValueError((prefix, lines[-3:]))


def recorded(run, net):
    root = Path(run)
    manifest = json.loads((root / "manifest.json").read_text())
    if manifest["candidate"]["network_sha256"] != net.stem or manifest["rules_source"] != "lishogi":
        raise ValueError(manifest)
    pair = json.loads((root / "pairs" / f"{1:020}.json").read_text())
    if pair["pair_number"] != 1 or [g["candidate_color"] for g in pair["games"]] != ["black", "white"]:
        raise ValueError(run)
    for game in pair["games"]:
        commands = []
        moves = pair["opening"]["moves"].copy()
        for turn in game["turns"]:
            if turn["side"] == game["candidate_color"]:
                commands.append("position startpos moves " + " ".join(moves) + "\ngo nodes 60000\n")
                if len(commands) == HANDS:
                    break
            moves.append(turn["response"]["usi"])
        if len(commands) != HANDS:
            raise ValueError("short game")
        yield commands


def control(tx, rx, name):
    os.write(tx, (name + "\n").encode())
    if not select([rx], [], [], 10)[0] or os.read(rx, 256) != b"ack\n\x00":
        raise ValueError("perf did not acknowledge " + name)


def workload(exe, net, games, outfile):
    ctl, send = os.pipe()
    recv, ack = os.pipe()
    args = ["perf", "stat", "-D", "-1", f"--control=fd:{ctl},{ack}", "-x,", "--no-big-num",
            "-e", ",".join("cpu_core/" + e + "/u" for e in EVENTS),
            "-o", str(outfile), "--", str(exe), "--protocol", "usi"]
    digest = sha256()
    seconds = 0.0
    setup = ("usi\nsetoption name RuleSet value lishogi\nsetoption name Threads value 1\n"
             "setoption name ResignValue value 99999\nsetoption name USI_Hash value 256\n"
             f"setoption name EvalFile value {net}\nisready\n")
    with subprocess.Popen(args, stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True,
                          pass_fds=(ctl, ack)) as p:
        try:
            os.close(ctl)
            os.close(ack)
            p.stdin.write(setup)
            p.stdin.flush()
            if f"info string network_sha256 {net.stem}" not in read_to(p, "readyok"):
                raise ValueError("wrong network")
            if not games:
                control(send, recv, "enable")
                p.stdin.write("bench depth 16 threads 1 repetitions 1\n")
                p.stdin.flush()
                lines = read_to(p, "info string end")
                control(send, recv, "disable")
                output = [s.split(" elapsed=")[0] for s in lines if s.startswith("info string position=")]
                if len(output) != 15:
                    raise ValueError(lines)
                summary, = [s for s in lines if s.startswith("info string summary: positions=15 depth=16 ")]
                seconds = float(re.search(r" elapsed=([\d.]+)s", summary)[1])
                digest.update(("\n".join(output) + "\n").encode())
            for commands in games:
                p.stdin.write("usinewgame\nisready\n")
                p.stdin.flush()
                read_to(p, "readyok")
                control(send, recv, "enable")
                for cmd in commands:
                    p.stdin.write(cmd)
                    p.stdin.flush()
                    lines = read_to(p, "bestmove ")
                    iterations = [s for s in lines if s.startswith("info depth ") and " nps " in s]
                    if not iterations:
                        raise ValueError(lines)
                    for s in iterations:
                        digest.update((re.sub(r" nps \d+ time \d+ ", " ", s) + "\n").encode())
                    digest.update((lines[-1] + "\n").encode())
                control(send, recv, "disable")
            p.stdin.write("quit\n")
            p.stdin.close()
            if p.wait(timeout=15) or p.stdout.read():
                raise ValueError("unclean exit")
        finally:
            os.close(send)
            os.close(recv)
            if p.poll() is None:
                p.stdin.close()
    result = {}
    for line in outfile.read_text().splitlines():
        if not line or line.startswith("#"):
            continue
        value, _, event, _, active, *_ = line.split(",")
        if float(active) != 100 or int(value) <= 0:
            raise ValueError(line)
        name = event.split("/")[1]
        if name in result:
            raise ValueError(event)
        result[name] = int(value)
    if set(result) != set(EVENTS):
        raise ValueError(result)
    if not games:
        result["search_seconds"] = seconds
    return dict(counts=result, digest=digest.hexdigest())


def run(root, net, match):
    if os.sched_getaffinity(0) != {3} or sha256(net.read_bytes()).hexdigest() != net.stem:
        raise ValueError((os.sched_getaffinity(0), net))
    games = list(recorded(match, net))
    checks = {}
    variants = ("reference", "key-first")
    with TemporaryDirectory() as temp:
        for index in range(ROUNDS):
            for label, inputs in (("bench", []), ("replay", games)):
                for name in (variants if index % 2 == 0 else variants[::-1]):
                    result = workload(root / name, net, inputs, Path(temp) / "record")
                    if result["digest"] != checks.setdefault(label, result["digest"]):
                        raise ValueError((name, label, result, checks))
                    print(json.dumps(dict(round=index + 1, variant=name, task=label, **result)), flush=True)


def report(path):
    # Two-tailed 95% Student t interval with nine degrees of freedom.
    t = 2.26215716285
    data, checks = {}, {}
    for line in Path(path).read_text().splitlines():
        row = json.loads(line)
        task = row["task"]
        if row["digest"] != checks.setdefault(task, row["digest"]):
            raise ValueError(row)
        key = task, row["round"], row["variant"]
        if key in data:
            raise ValueError(key)
        data[key] = row["counts"]
    if len(data) != 40 or ROUNDS != 10:
        raise ValueError(len(data))
    for task in ("bench", "replay"):
        print(task, checks[task])
        for metric in data[task, 1, "reference"]:
            ref, trial = [[data[task, i, name][metric] for i in range(1, ROUNDS + 1)]
                          for name in ("reference", "key-first")]
            ratios = [log(b / a) for a, b in zip(ref, trial, strict=True)]
            width = t * stdev(ratios) / sqrt(ROUNDS)
            mid = mean(ratios)
            print(metric, "means", mean(ref), mean(trial), "first three reference", ref[:3],
                  "ratio baseline / trial", exp(-mid), "interval", exp(-mid - width), exp(-mid + width))


if __name__ == "__main__":
    if sys.argv[1] == "run":
        _, _, directory, net, match = sys.argv
        run(Path(directory), Path(net), match)
    elif sys.argv[1] == "report":
        report(sys.argv[2])
    else:
        raise ValueError("run or report")
