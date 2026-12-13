#!/usr/bin/env python3
"""フェーズ0の測定スクリプト（条件L・条件M・条件T）。

指定したエンジンバイナリで問題を解き、以下を行う：
1. USI出力（mate-stage、mate-stats、mate-shortest、mate-cook、checkmate）を解析する。
2. 標準エラー出力のフェーズ0診断行（probe-*）を生ログディレクトリへ保存し、問題ごとに集計する。
3. contradictions == 0 を検査し、返された本手順（または上界手順）および余詰手順を別プロセスの審判（position + state）で先頭から再生して、申告手数でちょうど攻め方の勝ちになることを検証する。
4. SFENを含まないCSVとJSONを書き出す。
"""

from __future__ import annotations

import argparse
import csv
import json
import queue
import subprocess
import time
from collections import Counter
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

LONG_5: tuple[str, ...] = ("kh31", "sm48", "sns09", "sns21", "sm44")

STAT_16_KEYS = (
    "verified",
    "core",
    "verification",
    "reason",
    "visits",
    "nodes",
    "research_nodes",
    "verifier_positions",
    "store_failures",
    "researches",
    "contradictions",
    "reuses",
    "core_us",
    "verify_us",
    "research_us",
    "total_us",
)
NUMERIC_12_KEYS = frozenset(STAT_16_KEYS) - frozenset(
    ("verified", "core", "verification", "reason")
)


def parse_kv(tokens: list[str], line: str) -> dict[str, str]:
    out: dict[str, str] = {}
    for tok in tokens:
        if "=" not in tok:
            raise ValueError(f"malformed token {tok!r} in {line!r}")
        k, v = tok.split("=", 1)
        if k in out:
            raise ValueError(f"duplicate key {k!r} in {line!r}")
        out[k] = v
    return out


def parse_mate_stats(line: str) -> dict[str, str | int]:
    prefix = "info string mate-stats "
    tokens = line[len(prefix) :].strip().split()
    kv = parse_kv(tokens, line)
    if "error" in kv:
        raise RuntimeError(f"unexpected mate-stats error: {line!r}")
    if tuple(kv.keys()) != STAT_16_KEYS:
        raise ValueError(f"unexpected mate-stats keys in {line!r}")
    return {k: (int(kv[k]) if k in NUMERIC_12_KEYS else kv[k]) for k in STAT_16_KEYS}


def parse_mate_stage(line: str) -> dict[str, str | int]:
    prefix = "info string mate-stage "
    kv = parse_kv(line[len(prefix) :].strip().split(), line)
    return {
        "name": kv["name"],
        "plies": int(kv["plies"]),
        "visits": int(kv["visits"]),
        "time_us": int(kv["time_us"]),
    }


def parse_mate_shortest(line: str) -> dict[str, str | int]:
    prefix = "info string mate-shortest "
    kv = parse_kv(line[len(prefix) :].strip().split(), line)
    out: dict[str, str | int] = {
        "status": kv["status"],
        "plies": int(kv["plies"]),
        "line": kv["line"],
    }
    if "reason" in kv:
        out["reason"] = kv["reason"]
    return out


def parse_mate_cook(line: str) -> dict[str, str | int | list[str]]:
    prefix = "info string mate-cook "
    tokens = line[len(prefix) :].strip().split()
    moves: list[str] = []
    if "moves" in tokens:
        idx = tokens.index("moves")
        moves = tokens[idx + 1 :]
        tokens = tokens[:idx]
    kv = parse_kv(tokens, line)
    out: dict[str, str | int | list[str]] = {"status": kv["status"]}
    for int_k in ("limit", "ply", "plies"):
        if int_k in kv:
            out[int_k] = int(kv[int_k])
    for str_k in ("final_move", "move", "plies_status", "line", "reason"):
        if str_k in kv:
            out[str_k] = kv[str_k]
    if moves:
        out["moves"] = moves
    return out


def parse_probe_lines(stderr_text: str) -> dict[str, list[dict[str, str]]]:
    disproof_lines: list[dict[str, str]] = []
    attacker_queries: list[dict[str, str]] = []
    attacker_mismatches: list[dict[str, str]] = []
    attacker_stops: list[dict[str, str]] = []
    defender_steps: list[dict[str, str]] = []
    for raw in stderr_text.splitlines():
        line = raw.strip()
        if not line.startswith("probe-"):
            continue
        parts = line.split()
        tag = parts[0]
        kv = parse_kv(parts[1:], line)
        if tag == "probe-disproof-line":
            disproof_lines.append(kv)
        elif tag == "probe-attacker-query":
            attacker_queries.append(kv)
        elif tag == "probe-attacker-mismatch":
            attacker_mismatches.append(kv)
        elif tag == "probe-attacker-stop":
            attacker_stops.append(kv)
        elif tag == "probe-defender-step":
            defender_steps.append(kv)
    return {
        "disproof_lines": disproof_lines,
        "attacker_queries": attacker_queries,
        "attacker_mismatches": attacker_mismatches,
        "attacker_stops": attacker_stops,
        "defender_steps": defender_steps,
    }


def attacker_from_sfen(sfen: str) -> str:
    return "black" if sfen.split()[1] == "b" else "white"


def verify_replay_separate_process(
    binary: Path,
    core: str,
    rules: str,
    sfen: str,
    attacker_color: str,
    main_moves: list[str],
    main_plies: int,
    cook: dict[str, str | int | list[str]] | None,
    pid: str,
) -> None:
    if len(main_moves) != main_plies or main_plies <= 0:
        raise RuntimeError(
            f"{pid}: expected {main_plies} moves, got {len(main_moves)}"
        )
    proc = subprocess.Popen(
        ["taskset", "-c", core, str(binary), "--protocol", "usi"],
        stdin=subprocess.PIPE,
        stdout=subprocess.PIPE,
        stderr=subprocess.DEVNULL,
        text=True,
        bufsize=1,
    )

    def send(cmd: str) -> None:
        assert proc.stdin is not None
        proc.stdin.write(cmd + "\n")
        proc.stdin.flush()

    def read_until(prefix: str, ctx: str) -> str:
        assert proc.stdout is not None
        while True:
            line = proc.stdout.readline()
            if not line:
                raise RuntimeError(f"{pid}: EOF in referee check ({ctx})")
            line = line.rstrip("\r\n")
            if line.startswith("info string error:") or line.startswith("error"):
                raise RuntimeError(f"{pid}: referee error ({ctx}): {line}")
            if line == prefix or line.startswith(prefix + " "):
                return line

    def check_line(moves: list[str], expected_plies: int, label: str) -> None:
        if len(moves) != expected_plies or expected_plies <= 0:
            raise RuntimeError(
                f"{pid} ({label}): expected {expected_plies} moves, got {len(moves)}"
            )
        send("usinewgame")
        if moves[:-1]:
            send(f"position sfen {sfen} moves {' '.join(moves[:-1])}")
        else:
            send(f"position sfen {sfen}")
        send("state")
        st_before = read_until("state", f"{label} before")
        if not st_before.endswith(" status ongoing"):
            raise RuntimeError(
                f"{pid} ({label}): ended before ply {expected_plies}: {st_before}"
            )
        send("usinewgame")
        send(f"position sfen {sfen} moves {' '.join(moves)}")
        send("state")
        st_end = read_until("state", f"{label} end")
        if f" status win {attacker_color} " not in st_end:
            raise RuntimeError(
                f"{pid} ({label}): expected win for {attacker_color} at ply {expected_plies}, got {st_end}"
            )

    try:
        send("usi")
        read_until("usiok", "usi")
        send(f"setoption name RuleSet value {rules}")
        check_line(main_moves, main_plies, "checkmate")
        if cook is not None and cook["status"] == "found":
            cook_plies = int(cook["plies"])
            cook_limit = int(cook["limit"])
            if cook_plies > cook_limit:
                raise RuntimeError(
                    f"{pid}: cook plies {cook_plies} > limit {cook_limit}"
                )
            cook_moves = list(cook["moves"])  # type: ignore[arg-type]
            p = int(cook["ply"])
            if (
                cook_moves[:p] != main_moves[:p]
                or cook_moves[p] != cook["move"]
                or cook_moves[p] == main_moves[p]
            ):
                raise RuntimeError(f"{pid}: invalid cook divergence at ply {p}")
            check_line(cook_moves, cook_plies, "cook")
        send("quit")
        proc.wait(timeout=5)
    finally:
        if proc.poll() is None:
            proc.kill()


def select_rows(problems_csv: Path, problem_set: str) -> list[dict[str, str]]:
    with problems_csv.open("r", encoding="utf-8", newline="") as fh:
        all_rows = list(csv.DictReader(fh))
    by_id = {r["id"]: r for r in all_rows}
    if problem_set == "long5":
        return [by_id[pid] for pid in LONG_5]
    if problem_set == "m121":
        rows = [
            r
            for r in all_rows
            if r["noted_unsolvable"] == "False" and r["id"] != "kh01"
        ]
        if len(rows) != 121:
            raise RuntimeError(f"expected 121 problems for m121, got {len(rows)}")
        return rows
    raise ValueError(f"unknown problem set: {problem_set}")


def main() -> int:
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("--engine", type=Path, required=True)
    ap.add_argument("--referee-engine", type=Path, default=None)
    ap.add_argument("--eval-file", type=Path, required=True)
    ap.add_argument("--problems", type=Path, required=True)
    ap.add_argument("--set", dest="problem_set", choices=["long5", "m121"], required=True)
    ap.add_argument("--rules", default="JCSA")
    ap.add_argument("--hash-mib", type=int, default=1024)
    ap.add_argument("--goal", choices=["shortest", "shortest_and_cooks"], default="shortest_and_cooks")
    ap.add_argument("--nodes", type=int, default=None)
    ap.add_argument("--time-ms", type=int, default=None)
    ap.add_argument("--cores", required=True)
    ap.add_argument("--raw-dir", type=Path, required=True)
    ap.add_argument("--out-csv", type=Path, required=True)
    ap.add_argument("--out-json", type=Path, required=True)
    args = ap.parse_args()

    referee_bin = args.referee_engine or args.engine
    if (args.nodes is None) == (args.time_ms is None):
        raise RuntimeError("specify exactly one of --nodes or --time-ms")
    go_cmd = (
        f"go mate infinite nodes {args.nodes}"
        if args.nodes is not None
        else f"go mate {args.time_ms}"
    )

    rows = select_rows(args.problems, args.problem_set)
    args.raw_dir.mkdir(parents=True, exist_ok=True)
    core_list = [c.strip() for c in args.cores.split(",") if c.strip()]
    cores_q: queue.Queue[str] = queue.Queue()
    for c in core_list:
        cores_q.put(c)

    def solve_one(row: dict[str, str]) -> dict:
        core = cores_q.get()
        pid = row["id"]
        sfen = row["sfen"]
        coll_plies = int(row["limit"])
        attacker = attacker_from_sfen(sfen)
        stdout_path = args.raw_dir / f"{pid}.stdout"
        stderr_path = args.raw_dir / f"{pid}.stderr"
        try:
            with (
                stdout_path.open("w", encoding="utf-8") as out_f,
                stderr_path.open("w", encoding="utf-8") as err_f,
            ):
                proc = subprocess.Popen(
                    ["taskset", "-c", core, str(args.engine), "--protocol", "usi"],
                    stdin=subprocess.PIPE,
                    stdout=subprocess.PIPE,
                    stderr=err_f,
                    text=True,
                    bufsize=1,
                )

                def send(cmd: str) -> None:
                    assert proc.stdin is not None
                    proc.stdin.write(cmd + "\n")
                    proc.stdin.flush()

                def read_until(prefix: str, ctx: str) -> list[str]:
                    assert proc.stdout is not None
                    collected: list[str] = []
                    while True:
                        line = proc.stdout.readline()
                        if not line:
                            raise RuntimeError(f"{pid}: unexpected EOF during {ctx}")
                        if not line.startswith("info time "):
                            out_f.write(line)
                        s = line.rstrip("\r\n")
                        if s.startswith("info string error:") or s.startswith("error"):
                            raise RuntimeError(f"{pid}: engine error during {ctx}: {s}")
                        collected.append(s)
                        if s == prefix or s.startswith(prefix + " "):
                            return collected

                try:
                    send("usi")
                    read_until("usiok", "usi")
                    send(f"setoption name RuleSet value {args.rules}")
                    send(f"setoption name USI_Hash value {args.hash_mib}")
                    send(f"setoption name EvalFile value {args.eval_file}")
                    send(f"setoption name MateGoal value {args.goal}")
                    send("isready")
                    read_until("readyok", "isready")
                    send("usinewgame")
                    send(f"position sfen {sfen}")
                    t0 = time.perf_counter_ns()
                    send(go_cmd)
                    lines = read_until("checkmate", "go mate")
                    wall_us = (time.perf_counter_ns() - t0) // 1_000
                    send("quit")
                    proc.wait(timeout=5)
                finally:
                    if proc.poll() is None:
                        proc.kill()

            stages = [
                parse_mate_stage(l)
                for l in lines
                if l.startswith("info string mate-stage ")
            ]
            stats_lines = [
                l for l in lines if l.startswith("info string mate-stats ")
            ]
            shortest_lines = [
                l for l in lines if l.startswith("info string mate-shortest ")
            ]
            cook_lines = [
                l for l in lines if l.startswith("info string mate-cook ")
            ]
            checkmate = lines[-1]

            if len(stats_lines) != 1:
                raise RuntimeError(f"{pid}: expected 1 mate-stats line")
            stats = parse_mate_stats(stats_lines[0])
            if int(stats["contradictions"]) != 0 or stats["reason"] == "contradiction":
                raise RuntimeError(f"{pid}: contradiction in {stats_lines[0]}")

            shortest = (
                parse_mate_shortest(shortest_lines[0]) if shortest_lines else None
            )
            cook = parse_mate_cook(cook_lines[0]) if cook_lines else None
            if shortest and shortest.get("reason") == "contradiction":
                raise RuntimeError(f"{pid}: shortest contradiction")
            if cook and cook.get("reason") == "contradiction":
                raise RuntimeError(f"{pid}: cook contradiction")

            tokens = checkmate.split()[1:]
            has_moves = tokens not in (["nomate"], ["timeout"], ["notimplemented"])
            moves = tokens if has_moves else []

            if stats["verified"] == "mate":
                assert shortest is not None
                verify_replay_separate_process(
                    referee_bin,
                    core,
                    args.rules,
                    sfen,
                    attacker,
                    moves,
                    int(shortest["plies"]),
                    cook,
                    pid,
                )

            stage_first: dict[str, dict] = {}
            upper_count = 0
            for st in stages:
                name = str(st["name"])
                if name == "upper":
                    upper_count += 1
                if name not in stage_first:
                    stage_first[name] = st

            exists_plies = stage_first.get("exists", {}).get("plies")
            exists_visits = stage_first.get("exists", {}).get("visits")
            shortest_visits = stage_first.get("shortest", {}).get("visits")
            main_line_visits = stage_first.get("main_line", {}).get("visits")
            cooks_visits = stage_first.get("cooks", {}).get("visits")

            total_visits = int(stats["visits"])
            s1_visits = int(exists_visits) if exists_visits is not None else total_visits
            end2 = int(shortest_visits) if shortest_visits is not None else total_visits
            end3 = int(main_line_visits) if main_line_visits is not None else total_visits
            s2_visits = (end2 - s1_visits) if exists_visits is not None else 0
            s3_visits = (end3 - end2) if shortest_visits is not None else 0
            s4_visits = (total_visits - end3) if main_line_visits is not None else 0

            probes = parse_probe_lines(stderr_path.read_text(encoding="utf-8"))

            rec = {
                "id": pid,
                "collection_plies": coll_plies,
                "verified": stats["verified"],
                "initial_upper_plies": exists_plies,
                "stage2_upper_updates": upper_count,
                "shortest_status": shortest["status"] if shortest else None,
                "shortest_plies": shortest["plies"] if shortest else None,
                "line_status": shortest["line"] if shortest else None,
                "shortest_reason": shortest.get("reason") if shortest else stats["reason"],
                "cook_status": cook["status"] if cook else None,
                "cook_ply": cook.get("ply") if cook else None,
                "cook_move": cook.get("move") if cook else None,
                "cook_plies": cook.get("plies") if cook else None,
                "cook_plies_status": cook.get("plies_status") if cook else None,
                "cook_line_status": cook.get("line") if cook else None,
                "cook_reason": cook.get("reason") if cook else None,
                "exists_visits": exists_visits,
                "exists_us": stage_first.get("exists", {}).get("time_us"),
                "shortest_visits": shortest_visits,
                "shortest_us": stage_first.get("shortest", {}).get("time_us"),
                "main_line_visits": main_line_visits,
                "main_line_us": stage_first.get("main_line", {}).get("time_us"),
                "cooks_visits": cooks_visits,
                "cooks_us": stage_first.get("cooks", {}).get("time_us"),
                "stage1_visits": s1_visits,
                "stage2_visits": s2_visits,
                "stage3_visits": s3_visits,
                "stage4_visits": s4_visits,
                "wall_us": wall_us,
                "stats": stats,
                "moves": moves,
                "cook_moves": cook.get("moves", []) if cook else [],
                "probes": probes,
            }
            print(
                f"[{pid}] coll={coll_plies} init_u={exists_plies} "
                f"shortest={rec['shortest_status']}:{rec['shortest_plies']} "
                f"line={rec['line_status']} cook={rec['cook_status']} "
                f"s2={s2_visits} s3={s3_visits} total={total_visits} "
                f"total_s={int(stats['total_us'])/1e6:.2f}s",
                flush=True,
            )
            return rec
        finally:
            cores_q.put(core)

    t0 = time.monotonic()
    if len(core_list) == 1:
        records = [solve_one(r) for r in rows]
    else:
        with ThreadPoolExecutor(max_workers=len(core_list)) as pool:
            records = list(pool.map(solve_one, rows))
    wall_s = time.monotonic() - t0

    cook_c = Counter(r["cook_status"] for r in records if r["cook_status"] is not None)
    summary = {
        "problem_set": args.problem_set,
        "count": len(records),
        "goal": args.goal,
        "hash_mib": args.hash_mib,
        "nodes": args.nodes,
        "time_ms": args.time_ms,
        "wall_s": wall_s,
        "exists_mate": sum(1 for r in records if r["verified"] == "mate"),
        "shortest_exact": sum(1 for r in records if r["shortest_status"] == "exact"),
        "main_line_restored": sum(1 for r in records if r["line_status"] == "restored"),
        "cook_decided": cook_c["found"] + cook_c["none"],
        "cook_counts": dict(cook_c),
        "contradictions": sum(int(r["stats"]["contradictions"]) for r in records),
        "stage3_visits_total": sum(int(r["stage3_visits"]) for r in records),
        "visits_total": sum(int(r["stats"]["visits"]) for r in records),
        "total_us_sum": sum(int(r["stats"]["total_us"]) for r in records),
    }
    print(f"Summary: {json.dumps(summary, ensure_ascii=False)}", flush=True)

    args.out_json.parent.mkdir(parents=True, exist_ok=True)
    with args.out_json.open("w", encoding="utf-8") as fh:
        json.dump({"summary": summary, "records": records}, fh, indent=2, ensure_ascii=False)

    args.out_csv.parent.mkdir(parents=True, exist_ok=True)
    fields = [
        "id",
        "collection_plies",
        "verified",
        "initial_upper_plies",
        "stage2_upper_updates",
        "shortest_status",
        "shortest_plies",
        "line_status",
        "shortest_reason",
        "cook_status",
        "cook_ply",
        "cook_move",
        "cook_plies",
        "cook_plies_status",
        "cook_line_status",
        "cook_reason",
        "exists_visits",
        "shortest_visits",
        "main_line_visits",
        "cooks_visits",
        "stage1_visits",
        "stage2_visits",
        "stage3_visits",
        "stage4_visits",
        "visits",
        "nodes",
        "research_nodes",
        "verifier_positions",
        "store_failures",
        "researches",
        "contradictions",
        "reuses",
        "core_us",
        "verify_us",
        "research_us",
        "total_us",
        "wall_us",
        "moves",
        "cook_moves",
    ]
    stat_cols = (
        "visits",
        "nodes",
        "research_nodes",
        "verifier_positions",
        "store_failures",
        "researches",
        "contradictions",
        "reuses",
        "core_us",
        "verify_us",
        "research_us",
        "total_us",
    )
    with args.out_csv.open("w", encoding="utf-8", newline="") as fh:
        w = csv.DictWriter(fh, fieldnames=fields)
        w.writeheader()
        for r in records:
            row_out: dict[str, str | int] = {}
            for k in fields:
                if k in stat_cols:
                    row_out[k] = r["stats"][k]
                elif k in ("moves", "cook_moves"):
                    row_out[k] = " ".join(r[k])
                else:
                    v = r.get(k)
                    row_out[k] = "" if v is None else v
            w.writerow(row_out)
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
