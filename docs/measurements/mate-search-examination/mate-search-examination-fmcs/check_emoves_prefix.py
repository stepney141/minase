#!/usr/bin/env python3
"""fmcsに、fmcs自身の本手順の先頭k手を手順指定（/EMOVES）して解かせ、kごとの結果を表示する。

手順指定つきの実行が返す「不詰」を、fmcsの判定の根拠に使えるかどうかを確かめるための道具。
引数は compare.py と同じで、--id に問題を指定する。
"""
import argparse
import csv
import json
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

from compare import Ctx, Problem, load_fmcs
from fmcslib import load_graph, parse_fmo


def main():
    ap = argparse.ArgumentParser(description=__doc__)
    for name in ("minase-json", "problems", "fmcs-dir", "graphs", "engine", "eval-file", "wineprefix", "work"):
        ap.add_argument(f"--{name}", type=Path, required=True)
    ap.add_argument("--id", required=True)
    ap.add_argument("--launcher", default="compute taskset -c 8-19")
    ap.add_argument("--jobs", type=int, default=8)
    ap.add_argument("--limit-min", type=int, default=5)
    args = ap.parse_args()
    with args.problems.open(encoding="utf-8", newline="") as f:
        sfen = next(r["sfen"] for r in csv.DictReader(f) if r["id"] == args.id)
    record = next(r for r in json.loads(args.minase_json.read_text(encoding="utf-8"))["records"] if r["id"] == args.id)
    ctx = Ctx(args)
    p = Problem(ctx, args.id, sfen, record, load_graph(args.graphs / f"{args.id}.txt"))
    load_fmcs(p)
    n = len(p.fm_main)

    def one(k):
        out = p.run(f"prefix/{p.id}_{k}", p.fm_main[:k])
        got = parse_fmo(out) if out else None
        return k, ("出力なし" if got is None else f"{len(got.main)}手詰" if got.main else "不詰")

    with ThreadPoolExecutor(args.jobs) as pool:
        for k, result in pool.map(one, range(1, n + 1)):
            print(f"先頭{k}手を指定: {result}")
    ctx.ref.close()


if __name__ == "__main__":
    main()
