#!/usr/bin/env python3
"""補足の診断: 「摩天楼」の作意の途中から始まる縮小版（残りk手）を、目標 shortest で解く。

作意を先頭から 3257-k 手進めた局面を、履歴なしのSFENとして与える。
盤面と手番だけを写すので、先獅子の状態と成りの保留は引き継がない。
採否の判定には使わず、最短手数を確定できる長さの目安を得るために使う。
"""

from __future__ import annotations

import argparse
import importlib.util
import json
import sys
import time
from pathlib import Path

HERE = Path(__file__).resolve().parent


def load_module(name: str, path: Path):
    spec = importlib.util.spec_from_file_location(name, path)
    module = importlib.util.module_from_spec(spec)
    sys.modules[name] = module
    spec.loader.exec_module(module)
    return module


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--page", type=Path, required=True)
    parser.add_argument("--pages-helper", type=Path, required=True)
    parser.add_argument("--engine", type=Path, required=True)
    parser.add_argument("--referee-engine", type=Path, required=True)
    parser.add_argument("--eval-file", type=Path, required=True)
    parser.add_argument("--cores", required=True)
    parser.add_argument("--hash-mib", type=int, required=True)
    parser.add_argument("--nodes", type=int, required=True)
    parser.add_argument("--remaining", required=True)
    parser.add_argument("--out-csv", type=Path, required=True)
    parser.add_argument("--out-json", type=Path, required=True)
    args = parser.parse_args()

    pages = load_module("pages_helper", args.pages_helper)
    phase0 = load_module("run_phase0", HERE / "run_phase0.py")
    files, moves = pages.load_dhtml_page(args.page)
    total = 3257
    items = []
    for k in (int(x) for x in args.remaining.split(",")):
        prefix = total - k
        if prefix % 2 != 0:
            raise ValueError(f"remaining {k} leaves the defender to move")
        sfen = pages.board_to_sfen(pages.position_after(files, moves, prefix), prefix)
        items.append({"id": f"matenro_k{k}", "rules": "JCSA", "sfen": sfen, "moves": []})

    t0 = time.monotonic()
    records = phase0.execute_batch(
        items,
        args.engine,
        args.referee_engine,
        args.eval_file,
        [c for c in args.cores.split(",") if c],
        args.hash_mib,
        args.hash_mib,
        "shortest",
        "shortest",
        f"go mate infinite nodes {args.nodes}",
        fresh_per_item=True,
        measure_rss=True,
    )
    phase0.write_sfen_free_csv(args.out_csv, records, "shortest")
    args.out_json.write_text(
        json.dumps(
            {"cond": "tails", "wall_s": time.monotonic() - t0, "records": records},
            indent=2,
            ensure_ascii=False,
        ),
        encoding="utf-8",
    )
    for r in records:
        s = r["stats"]
        print(r["id"], s["verified"], s["visits"], r["shortest"], r["max_rss_kib"])
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
