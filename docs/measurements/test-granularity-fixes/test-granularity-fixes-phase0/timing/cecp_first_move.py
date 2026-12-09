#!/usr/bin/env python3
"""Measure external CECP go-to-first-move latency in fresh, alternating sessions."""

import argparse
from hashlib import file_digest
import json
import os
from pathlib import Path
import select
import statistics
import subprocess
from time import perf_counter_ns


BOARD = (
    "lfcsgekgscfl/a1b1txot1b1a/mvrhdqndhrvm/pppppppppppp/3i4i3/12/12/"
    "3I4I3/PPPPPPPPPPPP/MVRHDNQDHRVM/A1B1TOXT1B1A/LFCSGKEGSCFL"
)
RULES = "JCSA"
DEPTH = 1
CORES = 1
RUNS = 11
LIMIT_MS = 30
TIMEOUT = 15


def trial(engine, net, prepared):
    command = [engine, "--protocol", "cecp", "--search", "alphabeta"]
    with subprocess.Popen(command, stdin=subprocess.PIPE, stdout=subprocess.PIPE) as child:
        pending = b""
        received_at = 0

        def send(*commands):
            child.stdin.write(("\n".join(commands) + "\n").encode())
            child.stdin.flush()

        def expect(predicate, label):
            nonlocal pending, received_at
            deadline = perf_counter_ns() + TIMEOUT * 10**9
            while True:
                if b"\n" in pending:
                    line, pending = pending.split(b"\n", 1)
                    line = line.rstrip(b"\r")
                    if line.startswith((b"Error ", b"tellusererror ")):
                        raise RuntimeError(f"waiting for {label}: {line.decode()}")
                    if line.startswith(b"move ") and label != "move":
                        raise RuntimeError(f"move before go: {line.decode()}")
                    if predicate(line):
                        return line.decode(), received_at
                    continue
                remaining = (deadline - perf_counter_ns()) / 10**9
                if remaining <= 0 or not select.select([child.stdout], [], [], remaining)[0]:
                    raise TimeoutError(f"timed out waiting for {label}")
                chunk = os.read(child.stdout.fileno(), 4096)
                received_at = perf_counter_ns()
                if not chunk:
                    raise EOFError(f"engine closed stdout before {label}")
                pending += chunk

        try:
            send("xboard", "protover 2")
            expect(lambda line: line == b"feature done=1", "feature done=1")
            send("variant chu", f"option RuleSet={RULES}", f"option EvalFile={net}", f"cores {CORES}")
            if prepared:
                send("new", "ping 1")
                expect(lambda line: line == b"pong 1", "pong 1 (new)")
            send("force", f"setboard {BOARD} w", f"sd {DEPTH}", "ping 2")
            expect(lambda line: line == b"pong 2", "pong 2 (setboard)")
            started = perf_counter_ns()
            send("go")
            move, ended = expect(lambda line: line.startswith(b"move "), "move")
            send("quit")
            if child.wait(timeout=TIMEOUT) != 0:
                raise subprocess.CalledProcessError(child.returncode, command)
        finally:
            if child.poll() is None:
                child.kill()
    return {"ms": (ended - started) / 10**6, "move": move.removeprefix("move ")}


def summarize(samples):
    values = [sample["ms"] for sample in samples]
    q1, median, q3 = statistics.quantiles(values, n=4, method="inclusive")
    return {"count": len(values), "q1_ms": q1, "median_ms": median, "q3_ms": q3}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("engine", type=Path)
    parser.add_argument("net", type=Path, help="actual NNUE, not the test fixture")
    parser.add_argument("--baseline", type=Path, help="compare against a prior JSON report")
    args = parser.parse_args()
    engine, net = args.engine.resolve(strict=True), args.net.resolve(strict=True)
    with net.open("rb") as stream:
        digest = file_digest(stream, "sha256").hexdigest()
    settings = {"net_sha256": digest, "rules": RULES, "setboard": f"{BOARD} w",
                "depth": DEPTH, "cores": CORES, "runs_per_condition": RUNS}
    baseline = None
    if args.baseline:
        baseline = json.loads(args.baseline.read_text())
        if baseline["settings"] != settings:
            parser.error("baseline measurement settings do not match")

    samples = {"cold": [], "prepared": []}
    loadavg = []
    for _ in range(RUNS):
        for condition in samples:
            loadavg.append(os.getloadavg())
            samples[condition].append(trial(engine, net, prepared=condition == "prepared"))
    loadavg.append(os.getloadavg())
    summary = {condition: summarize(results) for condition, results in samples.items()}
    cold_minus_prepared = summary["cold"]["median_ms"] - summary["prepared"]["median_ms"]
    report = {"engine": str(engine), "net": str(net), "settings": settings,
              "summary": summary, "cold_minus_prepared_ms": cold_minus_prepared,
              "samples_cold_then_prepared": samples, "loadavg_1_5_15min": loadavg}
    passed = True
    if baseline is not None:
        increase = cold_minus_prepared - baseline["cold_minus_prepared_ms"]
        passed = increase < LIMIT_MS
        report.update(increase_ms=increase, limit_ms=LIMIT_MS, passed=passed)
    print(json.dumps(report, indent=2))
    return 0 if passed else 1


if __name__ == "__main__":
    raise SystemExit(main())
