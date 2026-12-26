#!/usr/bin/env python3
"""graph-dump.patch を当てた minase で条件Mを解き直し、最善手順のグラフを問題ごとに書き出す。

checkmate、mate-note、mate-notes の行が、入力の検討結果（--minase-json）と全問で一致することを確かめる。
一致しない問題が1つでもあれば終了コード1で終わる。
"""
import argparse, csv, json, os, subprocess, sys
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path


def solve(engine, eval_file, sfen, dump, core, hash_mib, budget):
    env = dict(os.environ, MSE_GRAPH_DUMP=str(dump), LC_ALL="C")
    p = subprocess.Popen(["taskset", "-c", str(core), str(engine), "--protocol", "usi"],
                         stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True, env=env)

    def send(s):
        p.stdin.write(s + "\n"); p.stdin.flush()

    def until(prefix):
        out = []
        while line := p.stdout.readline():
            line = line.rstrip("\r\n")
            if line.startswith(("info string error:", "error")):
                raise RuntimeError(line)
            out.append(line)
            if line == prefix or line.startswith(prefix + " "):
                return out
        raise RuntimeError("EOF")

    send("usi"); until("usiok")
    # measure.py の setup と同じ順序。
    send("setoption name RuleSet value JCSA")
    send("setoption name USI_Hash value 1")
    send("setoption name MateGoal value examine")
    send("setoption name MateCookExtraPlies value 0")
    send(f"setoption name EvalFile value {eval_file}")
    send("isready"); until("readyok")
    send(f"setoption name USI_Hash value {hash_mib}")
    send("usinewgame"); send(f"position sfen {sfen}")
    send(f"go mate {budget}")
    lines = until("checkmate")
    send("quit"); p.wait(timeout=60)
    return lines


def main():
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("--engine", type=Path, required=True)
    ap.add_argument("--eval-file", type=Path, required=True)
    ap.add_argument("--problems", type=Path, required=True)
    ap.add_argument("--minase-json", type=Path, required=True)
    ap.add_argument("--out", type=Path, required=True, help="グラフを書くディレクトリ")
    ap.add_argument("--cores", default="8,9,10,11")
    ap.add_argument("--hash", type=int, default=1024)
    ap.add_argument("--budget", default="infinite nodes 60000000")
    args = ap.parse_args()
    cores = args.cores.split(",")
    if len(cores) > 4:
        sys.exit("同時に動かす詰み探索は4個まで")
    sfens = {r["id"]: r["sfen"] for r in csv.DictReader(args.problems.open())}
    records = json.loads(args.minase_json.read_text())["records"]
    args.out.mkdir(parents=True, exist_ok=True)

    def lane(i):
        bad = []
        for rec in records[i::len(cores)]:
            lines = solve(args.engine, args.eval_file, sfens[rec["id"]], args.out / f"{rec['id']}.txt",
                          cores[i], args.hash, args.budget)
            got = [l for l in lines if l.startswith(("info string mate-note ", "info string mate-notes ", "checkmate"))]
            want = [n["raw"] for n in rec["notes"]] + [rec["notes_summary"]["raw"], "checkmate " + " ".join(rec["moves"])]
            if got != want:
                bad.append(rec["id"])
        return bad

    with ThreadPoolExecutor(len(cores)) as ex:
        bad = [b for r in ex.map(lane, range(len(cores))) for b in r]
    print(f"problems={len(records)} mismatched={len(bad)} {' '.join(sorted(bad))}")
    sys.exit(1 if bad else 0)


if __name__ == "__main__":
    main()
