"""計測用の差分 probe.patch を当てた minase に、指定した問題を MateGoal=shortest_and_cooks で解かせる。

問題ごとに <出力ディレクトリ>/<問題ID>.stdout（USIの出力）と <問題ID>.stderr（照会ごとの probe-query 行）を書く。
打ち切りは訪問数の上限だけで行うので、結果は機械の負荷に左右されない。
"""
import argparse, csv, queue, subprocess
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path


def solve(args, cores, row):
    core = cores.get()
    try:
        with open(args.out / f"{row['id']}.stdout", "w") as out, open(args.out / f"{row['id']}.stderr", "w") as err:
            proc = subprocess.Popen(["taskset", "-c", core, str(args.engine), "--protocol", "usi"],
                                    stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=err, text=True)

            def send(line):
                proc.stdin.write(line + "\n"); proc.stdin.flush()

            def wait_for(prefix):
                for line in proc.stdout:
                    if not line.startswith("info time "):
                        out.write(line)
                    if line.startswith("info string error") or line.startswith("error"):
                        raise RuntimeError(f"{row['id']}: {line}")
                    if line.startswith(prefix):
                        return
                raise RuntimeError(f"{row['id']}: エンジンが {prefix} を返さずに終了した")

            send("setoption name RuleSet value JCSA")
            send(f"setoption name USI_Hash value {args.hash_mib}")
            send(f"setoption name EvalFile value {args.eval_file}")
            send("setoption name MateGoal value shortest_and_cooks")
            send("isready"); wait_for("readyok")
            send("usinewgame")
            send(f"position sfen {row['sfen']}")
            send(f"go mate infinite nodes {args.nodes}")
            wait_for("checkmate")
            send("quit"); proc.wait()
        print(row["id"], "done", flush=True)
    finally:
        cores.put(core)


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--engine", type=Path, required=True)
    ap.add_argument("--eval-file", type=Path, required=True)
    ap.add_argument("--problems", type=Path, required=True)
    ap.add_argument("--ids", required=True, help="解く問題IDのコンマ区切り")
    ap.add_argument("--hash-mib", type=int, required=True)
    ap.add_argument("--nodes", type=int, required=True)
    ap.add_argument("--cores", required=True, help="固定先のコア番号のコンマ区切り")
    ap.add_argument("--out", type=Path, required=True)
    args = ap.parse_args()
    args.out.mkdir(parents=True, exist_ok=True)
    wanted = args.ids.split(",")
    rows = {r["id"]: r for r in csv.DictReader(open(args.problems))}
    cores = queue.Queue()
    core_list = args.cores.split(",")
    for core in core_list:
        cores.put(core)
    with ThreadPoolExecutor(len(core_list)) as pool:
        list(pool.map(lambda i: solve(args, cores, rows[i]), wanted))


if __name__ == "__main__":
    main()
