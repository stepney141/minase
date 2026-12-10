"""positions.csv の各局面を minase の go mate で解き、1問1行の結果CSVを書く。

1問ごとに新しいUSIプロセスを起動し、同時に動かすプロセスをそれぞれ別の性能コアへ固定する。
"""
import argparse, csv, queue, subprocess, time
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

STAT_KEYS = ["verified", "core", "verification", "reason", "visits", "nodes", "research_nodes",
             "verifier_positions", "store_failures", "researches", "contradictions",
             "core_us", "verify_us", "research_us", "total_us"]


def solve(args, cores, row):
    core = cores.get()
    try:
        proc = subprocess.Popen(["taskset", "-c", str(core), str(args.engine), "--protocol", "usi"],
                                stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True)
        def send(line):
            proc.stdin.write(line + "\n"); proc.stdin.flush()
        def wait_for(prefix):
            lines = []
            for line in proc.stdout:
                line = line.rstrip("\n")
                lines.append(line)
                if line.startswith("info string error") or line.startswith("error"):
                    raise RuntimeError(f"{row['id']}: {line}")
                if line.startswith(prefix):
                    return lines
            raise RuntimeError(f"{row['id']}: エンジンが {prefix} を返さずに終了した")
        started = time.monotonic()
        send(f"setoption name RuleSet value {args.rules}")
        send(f"setoption name USI_Hash value {args.hash_mib}")
        send(f"setoption name EvalFile value {args.eval_file}")
        send("isready"); wait_for("readyok")
        send("usinewgame")
        send(f"position sfen {row['sfen']}")
        go = time.monotonic()
        send(f"go mate {args.time_ms}")
        lines = wait_for("checkmate")
        done = time.monotonic()
        send("quit"); proc.wait()
        stats_line = next(l for l in lines if l.startswith("info string mate-stats "))
        stats = dict(item.split("=", 1) for item in stats_line.split()[3:])
        if list(stats) != STAT_KEYS:
            raise RuntimeError(f"{row['id']}: 統計行の項目が想定と異なる: {stats_line}")
        answer = lines[-1].split()[1:]
        result = {"id": row["id"], "limit": row["limit"], **stats,
                  "mate_len": len(answer) if stats["verified"] == "mate" else "",
                  "go_wall_s": f"{done - go:.3f}", "process_wall_s": f"{time.monotonic() - started:.3f}",
                  "moves": " ".join(answer)}
        print(result["id"], stats["verified"], stats["reason"], result["mate_len"], result["go_wall_s"], flush=True)
        return result
    finally:
        cores.put(core)


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--engine", type=Path, required=True)
    ap.add_argument("--eval-file", type=Path, required=True)
    ap.add_argument("--positions", type=Path, required=True)
    ap.add_argument("--rules", required=True)
    ap.add_argument("--hash-mib", type=int, required=True)
    ap.add_argument("--time-ms", type=int, required=True)
    ap.add_argument("--cores", required=True, help="固定先のコア番号のコンマ区切り")
    ap.add_argument("--out", type=Path, required=True)
    args = ap.parse_args()
    cores = queue.Queue()
    core_list = args.cores.split(",")
    for core in core_list:
        cores.put(core)
    rows = list(csv.DictReader(open(args.positions)))
    with ThreadPoolExecutor(len(core_list)) as pool:
        results = list(pool.map(lambda row: solve(args, cores, row), rows))
    with open(args.out, "w", newline="") as f:
        w = csv.DictWriter(f, fieldnames=list(results[0]))
        w.writeheader(); w.writerows(results)


if __name__ == "__main__":
    main()
