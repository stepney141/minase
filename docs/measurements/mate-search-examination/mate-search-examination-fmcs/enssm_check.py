#!/usr/bin/env python3
"""合流の手順がfmcsの木にあるのに非限定が出ない行について、早詰の確認を省く /ENSSM で結果が変わるかを調べる。

行ごとに、fmcsの本手順を分岐の直前まで手順指定し、/L1000 と /L1000 /ENSSM の2通りで実行して、
分岐の手に付いた注記の種類を表示する。引数は compare.py と同じ。対象の行は discrepancies.csv の
criterion_met が「満たさない」の行である。
"""
import argparse
import csv
import json
from pathlib import Path

from compare import Ctx, Problem, compare_main, load_fmcs
from fmcslib import load_graph, parse_fmo, token_to_usi


def notes_at(p, out, ply, usi):
    got = parse_fmo(out) if out else None
    if not got or not got.main:
        return "不詰または出力なし"
    line, dests = p.resolve_line(got.main)
    if line[:ply] != p.fm_main[:ply]:
        return "指定と違う手順"
    if line[ply] == usi:
        return "本手順"
    kinds = set()
    for note in got.notes:
        if note.move_no == ply + 1:
            try:
                if token_to_usi(note.token, dests[ply - 1] if ply else None, p.board(line[:ply]),
                                p.legal(line[:ply]))[0] == usi:
                    kinds.add(note.kind)
            except ValueError:
                pass
    return "＋".join(sorted(kinds)) or "注記なし"


def main():
    ap = argparse.ArgumentParser(description=__doc__)
    for name in ("minase-json", "problems", "fmcs-dir", "graphs", "engine", "eval-file", "wineprefix", "work", "out"):
        ap.add_argument(f"--{name}", type=Path, required=True)
    ap.add_argument("--launcher", default="compute taskset -c 8-19")
    ap.add_argument("--limit-min", type=int, default=5)
    args = ap.parse_args()
    with args.problems.open(encoding="utf-8", newline="") as f:
        sfens = {r["id"]: r["sfen"] for r in csv.DictReader(f)}
    records = {r["id"]: r for r in json.loads(args.minase_json.read_text(encoding="utf-8"))["records"]}
    with (args.out / "discrepancies.csv").open(encoding="utf-8", newline="") as f:
        rows = [r for r in csv.DictReader(f) if r["criterion_met"] == "満たさない"]
    ctx = Ctx(args)
    for r in rows:
        p = Problem(ctx, r["id"], sfens[r["id"]], records[r["id"]], load_graph(args.graphs / f"{r['id']}.txt"))
        load_fmcs(p)
        compare_main(p)
        ply = int(r["ply"])
        usi = p.usi_of_dump(p.fm_main[:ply], r["move"])
        name = f"enssm/{p.id}_{ply}"
        normal = notes_at(p, p.run(name + "_normal", p.fm_main[:ply], ("/L1000",)), ply, usi)
        skipped = notes_at(p, p.run(name + "_enssm", p.fm_main[:ply], ("/L1000", "/ENSSM")), ply, usi)
        print(f"{p.id} {ply + 1}手目 {r['move']}: 通常={normal} /ENSSM={skipped}")
    ctx.ref.close()


if __name__ == "__main__":
    main()
