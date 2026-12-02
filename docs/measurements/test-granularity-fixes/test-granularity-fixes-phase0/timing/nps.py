#!/usr/bin/env python3
"""Compare median alpha-beta bench NPS in alternating fresh processes."""

import argparse
from hashlib import file_digest
import json
import os
from pathlib import Path
import re
from statistics import median
import subprocess


DEPTH = 3
RULES = "JCSA"
THREADS = 1


def bench(engine, net):
    commands = ["usi", f"setoption name RuleSet value {RULES}",
                f"setoption name EvalFile value {net}", "isready",
                f"bench depth {DEPTH} threads {THREADS} repetitions 1", "quit"]
    result = subprocess.run(
        [engine, "--protocol", "usi", "--search", "alphabeta"],
        input="\n".join(commands) + "\n", text=True, capture_output=True, check=True, timeout=45,
    )
    if ("readyok" not in result.stdout.splitlines()
            or not result.stdout.rstrip().endswith("\ninfo string end")):
        raise RuntimeError(f"incomplete bench output:\n{result.stdout}\n{result.stderr}")
    summaries = re.findall(
        r"^info string summary: positions=(\d+) depth=\d+ nodes=\d+ elapsed=\S+ nps=(\d+)$",
        result.stdout, flags=re.MULTILINE,
    )
    if len(summaries) != 1 or not all(map(int, summaries[0])):
        raise RuntimeError(f"missing or invalid bench summary:\n{result.stdout}")
    count, nps = map(int, summaries[0])
    return result.stdout, count, nps


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("baseline", type=Path)
    parser.add_argument("candidate", type=Path)
    parser.add_argument("--net", type=Path, required=True)
    parser.add_argument("--runs", type=int, required=True, help="samples per executable")
    args = parser.parse_args()
    if args.runs < 1:
        parser.error("--runs must be positive")
    engines = [args.baseline.resolve(strict=True), args.candidate.resolve(strict=True)]
    net = args.net.resolve(strict=True)
    with net.open("rb") as stream:
        digest = file_digest(stream, "sha256").hexdigest()
    loadavg_before = os.getloadavg()
    pairs = [[bench(engine, net)[2] for engine in engines] for _ in range(args.runs)]
    loadavg_after = os.getloadavg()
    baseline, candidate = map(median, zip(*pairs))
    ratio = candidate / baseline
    print(json.dumps({"baseline": str(engines[0]), "candidate": str(engines[1]),
                      "net": str(net), "net_sha256": digest, "rules": RULES,
                      "depth": DEPTH, "threads": THREADS, "runs_per_binary": args.runs,
                      "pairs_baseline_then_candidate_nps": pairs,
                      "baseline_median_nps": baseline, "candidate_median_nps": candidate,
                      "candidate_over_baseline": ratio,
                      "minimum_ratio": 0.99, "passed": ratio >= 0.99,
                      "loadavg_1_5_15min_before": loadavg_before,
                      "loadavg_1_5_15min_after": loadavg_after}, indent=2))
    return 0 if ratio >= 0.99 else 1


if __name__ == "__main__":
    raise SystemExit(main())
