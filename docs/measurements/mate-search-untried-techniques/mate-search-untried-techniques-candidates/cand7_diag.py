#!/usr/bin/env python3
"""候補7の診断用ビルドを実行し、問題ごとの後退証明の計数（局面と手順を除く）をCSVへ書き出す。"""
from __future__ import annotations

import argparse
import csv
import json
import subprocess
from pathlib import Path


def send(proc: subprocess.Popen[str], cmd: str, wait_prefix: str) -> None:
    assert proc.stdin is not None and proc.stdout is not None and proc.stderr is not None
    proc.stdin.write(cmd + "\n")
    proc.stdin.flush()
    for line in proc.stdout:
        s = line.strip()
        if s == wait_prefix or s.startswith(wait_prefix + " "):
            return
    raise RuntimeError(f"EOF waiting for {wait_prefix}: {proc.stderr.read()}")


def parse_diag(stderr_text: str) -> dict[str, int]:
    for line in stderr_text.splitlines():
        s = line.strip()
        if s.startswith("msdg-cand7-diag "):
            kv = {}
            for tok in s.split()[1:]:
                k, v = tok.split("=", 1)
                kv[k] = int(v)
            return kv
    raise RuntimeError(f"missing msdg-cand7-diag line in stderr: {stderr_text}")


def main() -> None:
    ap = argparse.ArgumentParser()
    ap.add_argument("--engine", type=Path, required=True)
    ap.add_argument("--eval-file", type=Path, required=True)
    ap.add_argument("--matenro", type=Path, required=True)
    ap.add_argument("--long-csv", type=Path, required=True)
    ap.add_argument("--tail-csv", type=Path, required=True)
    ap.add_argument("--out", type=Path, required=True)
    args = ap.parse_args()

    cases: list[tuple[str, str, int, int]] = []
    mat = json.loads(args.matenro.read_text(encoding="utf-8"))
    cases.append(("matenro_diag", mat["sfen"], 256, 30_000_000))
    for row in csv.DictReader(args.long_csv.open(encoding="utf-8")):
        if row["id"] in ("tumechu12", "tumechu20"):
            cases.append((row["id"], row["sfen"], 1024, 200_000_000))
    for row in csv.DictReader(args.tail_csv.open(encoding="utf-8")):
        cases.append((row["id"], row["sfen"], 1024, 100_000_000))

    args.out.parent.mkdir(parents=True, exist_ok=True)
    with args.out.open("w", encoding="utf-8", newline="") as f:
        w = csv.writer(f)
        w.writerow(["id", "hash_mib", "visits_budget", "seeded_positions", "root_lower_hits", "query_budget_hits", "path_dep_unsaved"])
        for pid, sfen, hash_mib, budget in cases:
            parts = sfen.split()
            if "moves" in parts:
                idx = parts.index("moves")
                pos_cmd = f"position sfen {' '.join(parts[:idx])} moves {' '.join(parts[idx + 1:])}"
            else:
                pos_cmd = f"position sfen {sfen}"
            with subprocess.Popen(
                [str(args.engine), "--protocol", "usi"],
                stdin=subprocess.PIPE,
                stdout=subprocess.PIPE,
                stderr=subprocess.PIPE,
                text=True,
            ) as p:
                assert p.stdin is not None
                send(p, "usi", "usiok")
                p.stdin.write("setoption name RuleSet value JCSA\n")
                p.stdin.write(f"setoption name EvalFile value {args.eval_file}\n")
                p.stdin.write(f"setoption name USI_Hash value {hash_mib}\n")
                p.stdin.write("setoption name MateGoal value shortest\n")
                send(p, "isready", "readyok")
                p.stdin.write("usinewgame\n")
                send(p, "isready", "readyok")
                p.stdin.write(pos_cmd + "\n")
                send(p, f"go mate infinite nodes {budget}", "checkmate")
                p.stdin.write("quit\n")
                p.stdin.flush()
                _, err = p.communicate(timeout=30)
                kv = parse_diag(err)
                w.writerow([pid, hash_mib, budget, kv["seeded_positions"], kv["root_lower_hits"], kv["query_budget_hits"], kv["path_dep_unsaved"]])
                f.flush()


if __name__ == "__main__":
    main()
