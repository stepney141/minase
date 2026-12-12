#!/usr/bin/env python3
"""フェーズ0（mate-search-shortest-and-cooks）の標本37問専用測定・手順再生検査・方式選択スクリプト。

厳守事項：
- 対象は設計書が定める標本37問（SAMPLE_37）のみとし、標本以外の86問は読み込まず実行もしない。
- 出力するCSVおよびJSONには作品集の局面（SFEN）を一切含めない。
- 返された手順（本手順・上界の手順・余詰の手順）はすべてUSIの`position`と独自コマンド`state`で再生し、
  申告された手数`plies`の1手前では`status ongoing`であり、`plies`手目でちょうど攻め方の勝ち
  （`status win <black|white> ...`）になることを確かめる。
"""

from __future__ import annotations

import argparse
import csv
import json
import queue
import statistics
import subprocess
import time
from collections import Counter
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

SAMPLE_37: tuple[str, ...] = (
    "kh01",
    "kh05",
    "kh09",
    "kh13",
    "kh17",
    "kh18",
    "kh21",
    "kh25",
    "kh26",
    "kh29",
    "kh33",
    "kh37",
    "kh41",
    "kh45",
    "kh53",
    "kh57",
    "kh65",
    "kh69",
    "sm01",
    "sm05",
    "sm09",
    "sm13",
    "sm17",
    "sm25",
    "sm29",
    "sm33",
    "sm37",
    "sm41",
    "sm45",
    "sm49",
    "sns01",
    "sns09",
    "sns13",
    "sns17",
    "sns21",
    "sns25",
    "sns29",
)
assert len(SAMPLE_37) == 37 and len(set(SAMPLE_37)) == 37

STAT_KEYS = {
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
}
NUMERIC_STAT_KEYS = STAT_KEYS - {"verified", "core", "verification", "reason"}


def parse_kv_tokens(tokens: list[str], line: str) -> dict[str, str]:
    out: dict[str, str] = {}
    for tok in tokens:
        if "=" not in tok:
            raise ValueError(f"malformed key=value token {tok!r} in {line!r}")
        k, v = tok.split("=", 1)
        if k in out:
            raise ValueError(f"duplicate key {k!r} in {line!r}")
        out[k] = v
    return out


def parse_mate_stats(line: str) -> dict[str, str | int]:
    prefix = "info string mate-stats "
    if not line.startswith(prefix):
        raise ValueError(f"not mate-stats: {line!r}")
    kv = parse_kv_tokens(line[len(prefix) :].strip().split(), line)
    if set(kv.keys()) != STAT_KEYS:
        raise ValueError(f"mate-stats keys mismatch: {set(kv.keys()) ^ STAT_KEYS} in {line!r}")
    out: dict[str, str | int] = {
        "verified": kv["verified"],
        "core": kv["core"],
        "verification": kv["verification"],
        "reason": kv["reason"],
    }
    for k in NUMERIC_STAT_KEYS:
        out[k] = int(kv[k])
    return out


def parse_mate_stage(line: str) -> dict[str, str | int]:
    prefix = "info string mate-stage "
    kv = parse_kv_tokens(line[len(prefix) :].strip().split(), line)
    return {
        "name": kv["name"],
        "plies": int(kv["plies"]),
        "visits": int(kv["visits"]),
        "time_us": int(kv["time_us"]),
    }


def parse_mate_shortest(line: str) -> dict[str, str | int]:
    prefix = "info string mate-shortest "
    kv = parse_kv_tokens(line[len(prefix) :].strip().split(), line)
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
    rest = line[len(prefix) :].strip()
    tokens = rest.split()
    moves: list[str] = []
    if "moves" in tokens:
        idx = tokens.index("moves")
        moves = tokens[idx + 1 :]
        tokens = tokens[:idx]
    kv = parse_kv_tokens(tokens, line)
    out: dict[str, str | int | list[str]] = {"status": kv["status"]}
    for int_key in ("limit", "ply", "plies"):
        if int_key in kv:
            out[int_key] = int(kv[int_key])
    for str_key in ("final_move", "move", "plies_status", "line", "reason"):
        if str_key in kv:
            out[str_key] = kv[str_key]
    if moves:
        out["moves"] = moves
    return out


def parse_mate_probe(line: str) -> dict[str, str | int]:
    prefix = "info string mate-probe "
    kv = parse_kv_tokens(line[len(prefix) :].strip().split(), line)
    out: dict[str, str | int] = {}
    for k, v in kv.items():
        if v.isdigit():
            out[k] = int(v)
        else:
            out[k] = v
    return out


class UsiSession:
    def __init__(self, binary: Path, eval_file: Path | None = None, core: str | None = None) -> None:
        cmd = [str(binary), "--protocol", "usi"]
        if core is not None:
            cmd = ["taskset", "-c", str(core)] + cmd
        self.proc = subprocess.Popen(
            cmd,
            stdin=subprocess.PIPE,
            stdout=subprocess.PIPE,
            stderr=subprocess.PIPE,
            text=True,
            bufsize=1,
        )
        self.send("usi")
        self.read_until("usiok", "usi")
        if eval_file is not None:
            self.send(f"setoption name EvalFile value {eval_file}")

    def send(self, cmd: str) -> None:
        assert self.proc.stdin is not None
        self.proc.stdin.write(cmd + "\n")
        self.proc.stdin.flush()

    def read_line(self, context: str) -> str:
        assert self.proc.stdout is not None
        line = self.proc.stdout.readline()
        if not line:
            stderr = self.proc.stderr.read() if self.proc.stderr else ""
            raise RuntimeError(f"EOF during {context}; stderr={stderr}")
        line = line.rstrip("\r\n")
        if line.startswith("info string error:") or line.startswith("error"):
            raise RuntimeError(f"engine error during {context}: {line}")
        return line

    def read_until(self, prefix: str, context: str) -> list[str]:
        lines: list[str] = []
        while True:
            line = self.read_line(context)
            lines.append(line)
            if line == prefix or line.startswith(prefix + " "):
                return lines

    def verify_line_adjudication(
        self,
        rules: str,
        sfen: str,
        attacker_color: str,
        moves: list[str],
        expected_plies: int,
        label: str,
    ) -> None:
        if len(moves) != expected_plies or expected_plies <= 0:
            raise RuntimeError(
                f"{label}: expected {expected_plies} moves, got {len(moves)}: {moves}"
            )
        self.send(f"setoption name RuleSet value {rules}")
        # 1手前では ongoing であること
        self.send("usinewgame")
        if expected_plies == 1:
            self.send(f"position sfen {sfen}")
        else:
            prefix_moves = " ".join(moves[:-1])
            self.send(f"position sfen {sfen} moves {prefix_moves}")
        self.send("state")
        before_state = self.read_until("state", f"{label} before final move")[-1]
        if not before_state.endswith(" status ongoing"):
            raise RuntimeError(
                f"{label}: game ended before ply {expected_plies}: {before_state}"
            )
        # expected_plies 手目でちょうど攻め方の勝ちになること
        self.send("usinewgame")
        full_moves = " ".join(moves)
        self.send(f"position sfen {sfen} moves {full_moves}")
        self.send("state")
        end_state = self.read_until("state", f"{label} at final move")[-1]
        expected_win = f" status win {attacker_color} "
        if expected_win not in end_state:
            raise RuntimeError(
                f"{label}: expected attacker ({attacker_color}) win at ply {expected_plies}, got: {end_state}"
            )

    def close(self) -> None:
        if self.proc.poll() is None:
            try:
                self.send("quit")
                self.proc.wait(timeout=5)
            except Exception:
                self.proc.kill()


def attacker_from_sfen(sfen: str) -> str:
    parts = sfen.split()
    if len(parts) < 2 or parts[1] not in ("b", "w"):
        raise ValueError(f"cannot determine side to move from sfen")
    return "black" if parts[1] == "b" else "white"


def load_sample_rows(positions_csv: Path, only_ids: set[str] | None = None) -> list[dict[str, str]]:
    sample_set = set(SAMPLE_37)
    if only_ids is not None:
        unknown = only_ids - sample_set
        if unknown:
            raise ValueError(f"refusing non-sample problem IDs: {sorted(unknown)}")
        target_ids = only_ids
    else:
        target_ids = sample_set

    by_id: dict[str, dict[str, str]] = {}
    with positions_csv.open("r", encoding="utf-8", newline="") as fh:
        for row in csv.DictReader(fh):
            if row["id"] in target_ids:
                by_id[row["id"]] = row

    missing = target_ids - set(by_id.keys())
    if missing:
        raise RuntimeError(f"missing sample IDs in {positions_csv}: {sorted(missing)}")
    return [by_id[pid] for pid in SAMPLE_37 if pid in target_ids]


def run_command(args: argparse.Namespace) -> int:
    only_ids = None
    if args.problem_ids:
        only_ids = {x.strip() for x in args.problem_ids.split(",") if x.strip()}
    rows = load_sample_rows(args.positions, only_ids=only_ids)

    if args.nodes is not None and args.time_ms is not None:
        go_cmd = f"go mate {args.time_ms} nodes {args.nodes}"
    elif args.nodes is not None:
        go_cmd = f"go mate infinite nodes {args.nodes}"
    elif args.time_ms is not None:
        go_cmd = f"go mate {args.time_ms}"
    else:
        raise RuntimeError("either --nodes or --time-ms is required")

    core_list = [c.strip() for c in args.cores.split(",") if c.strip()]
    cores_q: queue.Queue[str] = queue.Queue()
    for c in core_list:
        cores_q.put(c)

    options: list[tuple[str, str]] = [
        ("USI_Hash", str(args.hash_mib)),
        ("RuleSet", args.rules),
        ("MateGoal", args.goal),
    ]
    if args.goal == "shortest_and_cooks":
        options.append(("MateCookExtraPlies", str(args.cook_extra_plies)))
        options.append(("MateCookFinalMove", "true" if args.cook_final_move else "false"))
    if args.tt_mode is not None:
        options.append(("MateProbeTtMode", args.tt_mode))
    if args.r1_path_rep is not None:
        options.append(("MateProbeR1PathRep", args.r1_path_rep))
    if args.disproof_reuse is not None:
        options.append(("MateProbeDisproofReuse", "true" if args.disproof_reuse else "false"))

    def solve_one(row: dict[str, str]) -> dict:
        core = cores_q.get()
        pid = row["id"]
        sfen = row["sfen"]
        collection_limit = int(row["limit"])
        attacker = attacker_from_sfen(sfen)
        try:
            sess = UsiSession(args.engine, eval_file=args.eval_file, core=core)
            try:
                for opt_name, opt_val in options:
                    sess.send(f"setoption name {opt_name} value {opt_val}")
                sess.send("isready")
                sess.read_until("readyok", f"isready {pid}")
                sess.send("usinewgame")
                sess.send(f"position sfen {sfen}")
                t0 = time.perf_counter_ns()
                sess.send(go_cmd)
                lines = sess.read_until("checkmate", f"go mate {pid}")
                wall_us = (time.perf_counter_ns() - t0) // 1_000
            finally:
                sess.close()

            stages = [
                parse_mate_stage(l) for l in lines if l.startswith("info string mate-stage ")
            ]
            probes = [
                parse_mate_probe(l) for l in lines if l.startswith("info string mate-probe ")
            ]
            stats_lines = [l for l in lines if l.startswith("info string mate-stats ")]
            shortest_lines = [
                l for l in lines if l.startswith("info string mate-shortest ")
            ]
            cook_lines = [l for l in lines if l.startswith("info string mate-cook ")]
            checkmate_line = lines[-1]

            if len(stats_lines) != 1:
                raise RuntimeError(f"{pid}: expected 1 mate-stats line, got {lines}")
            stats = parse_mate_stats(stats_lines[0])
            if int(stats["contradictions"]) != 0:
                raise RuntimeError(f"{pid}: non-zero contradictions in {stats_lines[0]}")

            shortest = parse_mate_shortest(shortest_lines[0]) if shortest_lines else None
            cook = parse_mate_cook(cook_lines[0]) if cook_lines else None
            probe = probes[0] if probes else {}

            checkmate_tokens = checkmate_line.split()[1:]
            has_mate_moves = checkmate_tokens not in (
                ["nomate"],
                ["timeout"],
                ["notimplemented"],
            )
            moves = checkmate_tokens if has_mate_moves else []

            # 独立セッションで手順再生を検査する
            if args.goal != "any" and stats["verified"] == "mate":
                if shortest is None:
                    raise RuntimeError(f"{pid}: missing mate-shortest line: {lines}")
                if not has_mate_moves:
                    raise RuntimeError(f"{pid}: expected mate moves, got {checkmate_line}")
                verifier = UsiSession(args.engine, eval_file=None, core=core)
                try:
                    verifier.verify_line_adjudication(
                        args.rules,
                        sfen,
                        attacker,
                        moves,
                        int(shortest["plies"]),
                        f"{pid} main/ub line",
                    )
                    if args.goal == "shortest_and_cooks":
                        if cook is None:
                            raise RuntimeError(f"{pid}: missing mate-cook line: {lines}")
                        if cook["status"] == "found":
                            cook_plies = int(cook["plies"])
                            cook_limit = int(cook["limit"])
                            if cook_plies > cook_limit:
                                raise RuntimeError(
                                    f"{pid}: cook plies {cook_plies} > limit {cook_limit}"
                                )
                            cook_moves = list(cook["moves"])  # type: ignore[arg-type]
                            diverge_ply = int(cook["ply"])
                            if cook_moves[:diverge_ply] != moves[:diverge_ply]:
                                raise RuntimeError(
                                    f"{pid}: cook prefix mismatch at ply {diverge_ply}"
                                )
                            if (
                                cook_moves[diverge_ply] != cook["move"]
                                or cook_moves[diverge_ply] == moves[diverge_ply]
                            ):
                                raise RuntimeError(
                                    f"{pid}: cook branch move invalid at ply {diverge_ply}"
                                )
                            verifier.verify_line_adjudication(
                                args.rules,
                                sfen,
                                attacker,
                                cook_moves,
                                cook_plies,
                                f"{pid} cook line",
                            )
                finally:
                    verifier.close()

            stage_by_name: dict[str, dict] = {}
            upper_updates: list[dict] = []
            for st in stages:
                name = str(st["name"])
                if name == "upper":
                    upper_updates.append(st)
                else:
                    stage_by_name[name] = st

            stage1_ub = (
                int(stage_by_name["exists"]["plies"])
                if "exists" in stage_by_name
                else (
                    int(probe["stage1_ub"])
                    if isinstance(probe.get("stage1_ub"), int)
                    else None
                )
            )
            ub_minus_collection = (
                stage1_ub - collection_limit if stage1_ub is not None else None
            )
            shortest_stage_visits = (
                int(stage_by_name["shortest"]["visits"])
                if "shortest" in stage_by_name
                else None
            )
            shortest_stage_us = (
                int(stage_by_name["shortest"]["time_us"])
                if "shortest" in stage_by_name
                else None
            )

            rec = {
                "id": pid,
                "collection_plies": collection_limit,
                "verified": stats["verified"],
                "stage1_ub": stage1_ub,
                "ub_minus_collection": ub_minus_collection,
                "shortest_status": shortest["status"] if shortest else None,
                "shortest_plies": shortest["plies"] if shortest else None,
                "shortest_stage_visits": shortest_stage_visits,
                "shortest_stage_us": shortest_stage_us,
                "line_status": shortest["line"] if shortest else None,
                "shortest_reason": shortest.get("reason") if shortest else stats["reason"],
                "cook_status": cook["status"] if cook else None,
                "cook_limit": cook.get("limit") if cook else None,
                "cook_final_move": cook.get("final_move") if cook else None,
                "cook_ply": cook.get("ply") if cook else None,
                "cook_move": cook.get("move") if cook else None,
                "cook_plies": cook.get("plies") if cook else None,
                "cook_plies_status": cook.get("plies_status") if cook else None,
                "cook_line_status": cook.get("line") if cook else None,
                "cook_reason": cook.get("reason") if cook else None,
                "stats": stats,
                "stages": stages,
                "upper_updates_count": len(upper_updates),
                "probe": probe,
                "wall_us": wall_us,
                "moves": moves,
                "cook_moves": cook.get("moves", []) if cook else [],
            }
            print(
                f"[{pid}] coll={collection_limit} ub={stage1_ub} "
                f"shortest={rec['shortest_status']}:{rec['shortest_plies']} "
                f"line={rec['line_status']} cook={rec['cook_status']} "
                f"visits={stats['visits']} total_s={int(stats['total_us'])/1e6:.3f}",
                flush=True,
            )
            return rec
        finally:
            cores_q.put(core)

    t_start = time.monotonic()
    if len(core_list) == 1:
        records = [solve_one(r) for r in rows]
    else:
        with ThreadPoolExecutor(max_workers=len(core_list)) as pool:
            records = list(pool.map(solve_one, rows))
    wall_elapsed_s = time.monotonic() - t_start

    stage1_solved = sum(1 for r in records if r["verified"] == "mate")
    stage1_exhausted = sum(1 for r in records if r["verified"] != "mate")
    shortest_exact = sum(1 for r in records if r["shortest_status"] == "exact")
    main_line_restored = sum(1 for r in records if r["line_status"] == "restored")
    cook_counts = Counter(r["cook_status"] for r in records if r["cook_status"] is not None)
    ub_diffs = [
        r["ub_minus_collection"]
        for r in records
        if r["ub_minus_collection"] is not None
    ]

    summary = {
        "problem_count": len(records),
        "rules": args.rules,
        "hash_mib": args.hash_mib,
        "goal": args.goal,
        "nodes": args.nodes,
        "time_ms": args.time_ms,
        "tt_mode": args.tt_mode,
        "r1_path_rep": args.r1_path_rep,
        "disproof_reuse": args.disproof_reuse,
        "cook_extra_plies": args.cook_extra_plies,
        "cook_final_move": args.cook_final_move,
        "stage1_solved": stage1_solved,
        "stage1_unsolved": stage1_exhausted,
        "shortest_exact_count": shortest_exact,
        "main_line_restored_count": main_line_restored,
        "cook_conclusion_count": cook_counts["found"] + cook_counts["none"],
        "cook_counts": dict(cook_counts),
        "contradictions_total": sum(int(r["stats"]["contradictions"]) for r in records),
        "visits_total": sum(int(r["stats"]["visits"]) for r in records),
        "nodes_total": sum(int(r["stats"]["nodes"]) for r in records),
        "verifier_positions_total": sum(
            int(r["stats"]["verifier_positions"]) for r in records
        ),
        "reuses_total": sum(int(r["stats"]["reuses"]) for r in records),
        "store_failures_total": sum(int(r["stats"]["store_failures"]) for r in records),
        "omitted_cutoff_total": sum(
            int(r["probe"].get("omitted_cutoff", 0)) for r in records
        ),
        "omitted_rep_total": sum(int(r["probe"].get("omitted_rep", 0)) for r in records),
        "stage12_visits_total": sum(
            int(r["probe"].get("stage1_visits", 0)) + int(r["probe"].get("stage2_visits", 0))
            for r in records
        ),
        "stage12_us_total": sum(
            int(r["probe"].get("stage1_us", 0)) + int(r["probe"].get("stage2_us", 0))
            for r in records
        ),
        "shortest_stage_us_exact_total": sum(
            int(r["shortest_stage_us"])
            for r in records
            if r["shortest_stage_us"] is not None
        ),
        "search_and_verify_us_total": sum(
            int(r["stats"]["total_us"]) for r in records
        ),
        "ub_minus_collection_exact_zero": sum(1 for d in ub_diffs if d == 0),
        "ub_minus_collection_max": max(ub_diffs) if ub_diffs else None,
        "wall_elapsed_s": wall_elapsed_s,
    }

    print(
        f"SUMMARY: n={len(records)} stage1={stage1_solved} (unsolved={stage1_exhausted}) "
        f"shortest={shortest_exact} main_line={main_line_restored} "
        f"cooks_decided={summary['cook_conclusion_count']} ({dict(cook_counts)}) "
        f"visits={summary['visits_total']} total_s={summary['search_and_verify_us_total']/1e6:.3f} "
        f"wall_s={wall_elapsed_s:.2f}",
        flush=True,
    )

    if args.out_json:
        args.out_json.parent.mkdir(parents=True, exist_ok=True)
        with args.out_json.open("w", encoding="utf-8") as fh:
            json.dump({"summary": summary, "records": records}, fh, indent=2, ensure_ascii=False)

    if args.out_csv:
        args.out_csv.parent.mkdir(parents=True, exist_ok=True)
        fieldnames = [
            "id",
            "collection_plies",
            "verified",
            "stage1_ub",
            "ub_minus_collection",
            "shortest_status",
            "shortest_plies",
            "line_status",
            "shortest_reason",
            "cook_status",
            "cook_limit",
            "cook_final_move",
            "cook_ply",
            "cook_move",
            "cook_plies",
            "cook_plies_status",
            "cook_line_status",
            "cook_reason",
            "visits",
            "nodes",
            "research_nodes",
            "verifier_positions",
            "store_failures",
            "researches",
            "contradictions",
            "reuses",
            "omitted_cutoff",
            "omitted_rep",
            "stage1_visits",
            "stage1_us",
            "stage2_visits",
            "stage2_us",
            "stage3_visits",
            "stage3_us",
            "stage4_visits",
            "stage4_us",
            "total_us",
            "iters",
            "moves",
            "cook_moves",
        ]
        with args.out_csv.open("w", encoding="utf-8", newline="") as fh:
            writer = csv.DictWriter(fh, fieldnames=fieldnames)
            writer.writeheader()
            for r in records:
                st = r["stats"]
                pr = r["probe"]
                writer.writerow(
                    {
                        "id": r["id"],
                        "collection_plies": r["collection_plies"],
                        "verified": r["verified"],
                        "stage1_ub": r["stage1_ub"] if r["stage1_ub"] is not None else "",
                        "ub_minus_collection": (
                            r["ub_minus_collection"]
                            if r["ub_minus_collection"] is not None
                            else ""
                        ),
                        "shortest_status": r["shortest_status"] or "",
                        "shortest_plies": (
                            r["shortest_plies"] if r["shortest_plies"] is not None else ""
                        ),
                        "line_status": r["line_status"] or "",
                        "shortest_reason": r["shortest_reason"] or "",
                        "cook_status": r["cook_status"] or "",
                        "cook_limit": r["cook_limit"] if r["cook_limit"] is not None else "",
                        "cook_final_move": r["cook_final_move"] or "",
                        "cook_ply": r["cook_ply"] if r["cook_ply"] is not None else "",
                        "cook_move": r["cook_move"] or "",
                        "cook_plies": r["cook_plies"] if r["cook_plies"] is not None else "",
                        "cook_plies_status": r["cook_plies_status"] or "",
                        "cook_line_status": r["cook_line_status"] or "",
                        "cook_reason": r["cook_reason"] or "",
                        "visits": st["visits"],
                        "nodes": st["nodes"],
                        "research_nodes": st["research_nodes"],
                        "verifier_positions": st["verifier_positions"],
                        "store_failures": st["store_failures"],
                        "researches": st["researches"],
                        "contradictions": st["contradictions"],
                        "reuses": st["reuses"],
                        "omitted_cutoff": pr.get("omitted_cutoff", ""),
                        "omitted_rep": pr.get("omitted_rep", ""),
                        "stage1_visits": pr.get("stage1_visits", ""),
                        "stage1_us": pr.get("stage1_us", ""),
                        "stage2_visits": pr.get("stage2_visits", ""),
                        "stage2_us": pr.get("stage2_us", ""),
                        "stage3_visits": pr.get("stage3_visits", ""),
                        "stage3_us": pr.get("stage3_us", ""),
                        "stage4_visits": pr.get("stage4_visits", ""),
                        "stage4_us": pr.get("stage4_us", ""),
                        "total_us": st["total_us"],
                        "iters": pr.get("iters", ""),
                        "moves": " ".join(r["moves"]),
                        "cook_moves": " ".join(r["cook_moves"]),
                    }
                )
    return 0


def build_parser() -> argparse.ArgumentParser:
    p = argparse.ArgumentParser(description=__doc__)
    sub = p.add_subparsers(dest="cmd", required=True)
    run_p = sub.add_parser("run")
    run_p.add_argument("--engine", type=Path, required=True)
    run_p.add_argument("--eval-file", type=Path, required=True)
    run_p.add_argument("--positions", type=Path, required=True)
    run_p.add_argument("--rules", default="JCSA")
    run_p.add_argument("--hash-mib", type=int, default=1024)
    run_p.add_argument(
        "--goal", choices=["any", "shortest", "shortest_and_cooks"], default="shortest"
    )
    run_p.add_argument("--nodes", type=int, default=None)
    run_p.add_argument("--time-ms", type=int, default=None)
    run_p.add_argument("--cores", default="0,1,2,3,4,5,6,7")
    run_p.add_argument("--problem-ids", default=None)
    run_p.add_argument(
        "--tt-mode",
        choices=["none", "remaining_key", "dual_key", "lower_bound"],
        default=None,
    )
    run_p.add_argument("--r1-path-rep", choices=["exclude", "normal"], default=None)
    run_p.add_argument(
        "--disproof-reuse",
        type=lambda s: s.lower() == "true",
        default=None,
    )
    run_p.add_argument("--cook-extra-plies", type=int, default=0)
    run_p.add_argument(
        "--cook-final-move",
        type=lambda s: s.lower() == "true",
        default=False,
    )
    run_p.add_argument("--out-csv", type=Path, default=None)
    run_p.add_argument("--out-json", type=Path, default=None)
    return p


def main() -> int:
    args = build_parser().parse_args()
    if args.cmd == "run":
        return run_command(args)
    raise AssertionError(args.cmd)


if __name__ == "__main__":
    raise SystemExit(main())
