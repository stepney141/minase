"""problems.csv の各局面を minase の go mate で解き、1問1行の結果CSVを書く。

1問ごとに新しいUSIプロセスを起動し、同時に動かすプロセスをそれぞれ別の性能コアへ固定する。
時刻は、go mate を送ってから該当の行を受け取るまでの実時間であり、置換表の確保を含み、
プロセスの起動と isready（評価ネットの読み込み）を含まない。
  exists_s, shortest_s, main_line_s, cooks_s  工程の結論を知らせる info string mate-stage の行（目標が any のときは出ない）
  checkmate_s                                 checkmate の行
"""
import argparse, csv, os, queue, subprocess, time
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

STAT_KEYS = ["verified", "core", "verification", "reason", "visits", "nodes", "research_nodes",
             "verifier_positions", "store_failures", "researches", "contradictions", "reuses",
             "core_us", "verify_us", "research_us", "total_us"]
STAGES = ["exists", "shortest", "main_line", "cooks"]


def fields(line, skip):
    """「info string <名前> k=v k=v ... [moves ...]」の k=v を辞書にする。"""
    return dict(item.split("=", 1) for item in line.split()[skip:] if "=" in item)


def solve(args, cores, row):
    core = cores.get()
    try:
        started = time.monotonic()
        proc = subprocess.Popen(["taskset", "-c", core, str(args.engine), "--protocol", "usi"],
                                stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True)

        def send(line):
            proc.stdin.write(line + "\n"); proc.stdin.flush()

        def wait_for(prefix, origin=None):
            lines = []
            for line in proc.stdout:
                line = line.rstrip("\n")
                lines.append((time.monotonic() - origin if origin is not None else None, line))
                if line.startswith("info string error") or line.startswith("error"):
                    raise RuntimeError(f"{row['id']}: {line}")
                if line.startswith(prefix):
                    return lines
            raise RuntimeError(f"{row['id']}: エンジンが {prefix} を返さずに終了した")

        send(f"setoption name RuleSet value {args.rules}")
        send(f"setoption name USI_Hash value {args.hash_mib}")
        send(f"setoption name EvalFile value {args.eval_file}")
        send(f"setoption name MateGoal value {args.goal}")
        send("isready"); wait_for("readyok")
        send("usinewgame")
        send(f"position sfen {row['sfen']}")
        go = time.monotonic()
        send(f"go mate {args.time_ms}")
        lines = wait_for("checkmate", go)
        send("quit"); proc.stdin.close()
        _, status, usage = os.wait4(proc.pid, 0)
        proc.returncode = os.waitstatus_to_exitcode(status)
        if proc.returncode != 0:
            raise RuntimeError(f"{row['id']}: エンジンが終了コード {proc.returncode} で終了した")

        def only(prefix):
            found = [l for _, l in lines if l.startswith(prefix)]
            if len(found) > 1:
                raise RuntimeError(f"{row['id']}: {prefix} の行が複数ある")
            return found[0] if found else None

        stats = fields(only("info string mate-stats "), 3)
        if list(stats) != STAT_KEYS:
            raise RuntimeError(f"{row['id']}: 統計行の項目が想定と異なる: {stats}")
        if stats["contradictions"] != "0":
            raise RuntimeError(f"{row['id']}: 探索核と審判層の矛盾がある: {stats}")
        shortest_line, cook_line = only("info string mate-shortest "), only("info string mate-cook ")
        shortest = fields(shortest_line, 3) if shortest_line else {}
        cook = fields(cook_line.split(" moves ")[0], 3) if cook_line else {}
        stage_s = {}
        for t, line in lines:
            if line.startswith("info string mate-stage "):
                stage_s.setdefault(fields(line, 3)["name"], t)
        checkmate_s, checkmate = lines[-1]
        answer = checkmate.split()[1:]
        result = {"id": row["id"], "limit": row["limit"], **stats,
                  "shortest_status": shortest.get("status", ""), "shortest_plies": shortest.get("plies", ""),
                  "line_status": shortest.get("line", ""), "shortest_reason": shortest.get("reason", ""),
                  "cook_status": cook.get("status", ""), "cook_plies": cook.get("plies", ""),
                  "cook_reason": cook.get("reason", ""),
                  **{f"{name}_s": f"{stage_s[name]:.3f}" if name in stage_s else "" for name in STAGES},
                  "checkmate_s": f"{checkmate_s:.3f}",
                  "answer_len": len(answer) if stats["verified"] == "mate" else "",
                  "process_wall_s": f"{time.monotonic() - started:.3f}",
                  "max_rss_mb": round(usage.ru_maxrss / 1024),
                  "moves": " ".join(answer)}
        print(result["id"], stats["verified"], stats["reason"], result["shortest_status"], result["line_status"],
              result["cook_status"], result["checkmate_s"], flush=True)
        return result
    finally:
        cores.put(core)


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--engine", type=Path, required=True)
    ap.add_argument("--eval-file", type=Path, required=True)
    ap.add_argument("--problems", type=Path, required=True)
    ap.add_argument("--rules", required=True)
    ap.add_argument("--hash-mib", type=int, required=True)
    ap.add_argument("--time-ms", type=int, required=True)
    ap.add_argument("--goal", required=True, choices=["any", "shortest", "shortest_and_cooks"])
    ap.add_argument("--cores", required=True, help="固定先のコア番号のコンマ区切り")
    ap.add_argument("--out", type=Path, required=True)
    args = ap.parse_args()
    cores = queue.Queue()
    core_list = args.cores.split(",")
    for core in core_list:
        cores.put(core)
    rows = list(csv.DictReader(open(args.problems)))
    with ThreadPoolExecutor(len(core_list)) as pool:
        results = list(pool.map(lambda row: solve(args, cores, row), rows))
    with open(args.out, "w", newline="") as f:
        w = csv.DictWriter(f, fieldnames=list(results[0]))
        w.writeheader(); w.writerows(results)


if __name__ == "__main__":
    main()
