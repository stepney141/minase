"""異なるNNUE形式を読む2版の探索速度（bench nps）を交互に計測して比較する。"""

import argparse
import json
import sys
from pathlib import Path

BENCH_SCRIPTS_DIR = Path(__file__).resolve().parents[4] / "scripts" / "bench"
sys.path.insert(0, str(BENCH_SCRIPTS_DIR))

import bench_compare  # noqa: E402
import bench_usi  # noqa: E402


def run_net_bench(binary, eval_file, rules, depth, threads, repetitions):
    commands = [
        f"setoption name RuleSet value {rules}",
        f"setoption name EvalFile value {eval_file}",
        "isready",
        f"bench depth {depth} threads {threads} repetitions {repetitions}",
    ]
    return bench_usi.run_usi(binary, commands)


def measure(args):
    targets = [
        ("parent", args.parent_bin, args.parent_net),
        ("candidate", args.candidate_bin, args.candidate_net),
    ]
    samples = {"parent": [], "candidate": []}
    for _ in range(args.rounds):
        for label, binary, eval_file in targets:
            output = run_net_bench(
                binary,
                eval_file,
                args.rules,
                args.depth,
                args.threads,
                args.repetitions,
            )
            samples[label].append(
                bench_compare.parse_median(bench_compare.bench_output(output))
            )
    summary = bench_compare.summarize(samples)
    ratios = {
        metric: bench_compare.ratio(
            summary["candidate"][metric], summary["parent"][metric]
        )
        for metric in ("nps", "nodes", "elapsed")
    }
    return {
        "rules": args.rules,
        "depth": args.depth,
        "threads": args.threads,
        "repetitions": args.repetitions,
        "rounds": args.rounds,
        "samples": samples,
        "summary": summary,
        "ratios": ratios,
    }


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--parent-bin", required=True)
    parser.add_argument("--parent-net", required=True)
    parser.add_argument("--candidate-bin", required=True)
    parser.add_argument("--candidate-net", required=True)
    parser.add_argument("--rules", default="lishogi")
    parser.add_argument("--depth", type=int, default=5)
    parser.add_argument("--threads", type=int, default=1)
    parser.add_argument("--repetitions", type=int, default=3)
    parser.add_argument("--rounds", type=int, default=5)
    args = parser.parse_args()
    print(json.dumps(measure(args), indent=2))


if __name__ == "__main__":
    main()
