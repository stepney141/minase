#!/usr/bin/env python3
"""最終測定・完了条件検証スクリプト（mate-search-line-from-disproof フェーズ3）。

サポートするサブコマンド：
- `verify-cond-ac`: `docs/measurements/mate-search-shortest-and-cooks/scripts/measure.py` で実行した
  条件A・条件CのJSON出力について、返されたすべての詰み手順を別プロセスの審判（`position` + `state`）で再生検証し、
  SFENを含まない集計CSV（`cond-a-256mib.csv`, `cond-c-256mib.csv`, `cond-c-16mib.csv`）を書き出す。
- `cond-c2`: 条件C2（固定局面集338局面、各局面の規則セットと履歴、`MateGoal=shortest`、256 MiB、訪問数20万）を実行し、
  別プロセスの審判で全手順を再生検証してCSVとJSONを書き出す。
- `solve`: 条件L（長手数5問、訪問数3億）、条件M（121問、訪問数6,000万）、または条件T（121問、1問5分）を実行し、
  別プロセスの審判で本手順（または上界手順）および余詰手順を再生検証して、SFENを含まないCSVとJSONを書き出す。
- `verify-criteria`: 基準（`v3.4.0`）と変更後の全条件（A, C, C2, L, M, T）の結果を突き合わせ、
  設計書の完了条件の項目2〜9をすべて検査して `final-summary.json` を書き出す。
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
CRIT6_CAPS = {
    "kh31": 27_171_711,
    "sm48": 24_119_857,
    "sns09": 19_539_679,
    "sns21": 15_078_313,
    "sm44": 18_232_790,
}
CRIT6_TOTAL_CAP = 50_000_000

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
TIME_4_KEYS = frozenset(("core_us", "verify_us", "research_us", "total_us"))
DETERMINISTIC_12_KEYS = tuple(k for k in STAT_16_KEYS if k not in TIME_4_KEYS)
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
        if len(kv) != 1:
            raise ValueError(f"mixed error in mate-stats: {line!r}")
        if kv["error"] == "tt_alloc_failed":
            raise RuntimeError(f"tt_alloc_failed: {line!r}")
        return {"error": kv["error"]}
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


class RefereeProcess:
    """探索とは別のプロセスでUSIの`position`と`state`により手順を再生検証する審判。"""

    def __init__(self, binary: Path, core: str | None = None) -> None:
        cmd = [str(binary), "--protocol", "usi"]
        if core is not None:
            cmd = ["taskset", "-c", str(core)] + cmd
        self.proc = subprocess.Popen(
            cmd,
            stdin=subprocess.PIPE,
            stdout=subprocess.PIPE,
            stderr=subprocess.DEVNULL,
            text=True,
            bufsize=1,
        )
        self.send("usi")
        self.read_until("usiok", "usi")

    def send(self, cmd: str) -> None:
        assert self.proc.stdin is not None
        self.proc.stdin.write(cmd + "\n")
        self.proc.stdin.flush()

    def read_until(self, prefix: str, ctx: str) -> str:
        assert self.proc.stdout is not None
        while True:
            line = self.proc.stdout.readline()
            if not line:
                raise RuntimeError(f"EOF from referee during {ctx}")
            s = line.rstrip("\r\n")
            if s.startswith("info string error:") or s.startswith("error"):
                raise RuntimeError(f"referee error during {ctx}: {s}")
            if s == prefix or s.startswith(prefix + " "):
                return s

    def verify_line(
        self,
        rules: str,
        sfen: str | None,
        base_moves: list[str],
        line_moves: list[str],
        expected_plies: int | None,
        label: str,
    ) -> None:
        if not line_moves:
            raise RuntimeError(f"{label}: empty mate line")
        if expected_plies is not None and len(line_moves) != expected_plies:
            raise RuntimeError(
                f"{label}: expected {expected_plies} moves, got {len(line_moves)}"
            )
        plies = len(line_moves)
        pos_base = f"position sfen {sfen}" if sfen else "position startpos"
        self.send(f"setoption name RuleSet value {rules}")

        # 根の局面の手番（攻め方の色）と ongoing を確認する
        self.send("usinewgame")
        if base_moves:
            self.send(f"{pos_base} moves {' '.join(base_moves)}")
        else:
            self.send(pos_base)
        self.send("state")
        st_root = self.read_until("state", f"{label} root")
        if not st_root.endswith(" status ongoing"):
            raise RuntimeError(f"{label}: root is not ongoing: {st_root}")
        # `state rules <R> board <B> <b|w> status ongoing`
        root_tokens = st_root.split()
        status_idx = root_tokens.index("status")
        turn_tok = root_tokens[status_idx - 1]
        if turn_tok not in ("b", "w"):
            raise RuntimeError(f"{label}: unexpected turn token in {st_root}")
        attacker_color = "black" if turn_tok == "b" else "white"

        # plies - 1 手目までは ongoing であること
        if plies > 1:
            self.send("usinewgame")
            prefix_all = base_moves + line_moves[:-1]
            self.send(f"{pos_base} moves {' '.join(prefix_all)}")
            self.send("state")
            st_before = self.read_until("state", f"{label} before end")
            if not st_before.endswith(" status ongoing"):
                raise RuntimeError(
                    f"{label}: ended early before ply {plies}: {st_before}"
                )

        # plies 手目でちょうど攻め方の勝ちになること
        self.send("usinewgame")
        full_all = base_moves + line_moves
        self.send(f"{pos_base} moves {' '.join(full_all)}")
        self.send("state")
        st_end = self.read_until("state", f"{label} at end")
        if f" status win {attacker_color} " not in st_end:
            raise RuntimeError(
                f"{label}: expected win for {attacker_color} at ply {plies}, got {st_end}"
            )

    def close(self) -> None:
        if self.proc.poll() is None:
            try:
                self.send("quit")
                self.proc.wait(timeout=5)
            except Exception:
                self.proc.kill()


def cmd_verify_cond_ac(args: argparse.Namespace) -> int:
    pos_by_id = {
        r["id"]: r
        for r in csv.DictReader(args.positions.open("r", encoding="utf-8", newline=""))
    }
    corpus_data = json.loads(args.corpus.read_text(encoding="utf-8"))
    corpus_items = (
        corpus_data["positions"] if isinstance(corpus_data, dict) else corpus_data
    )
    corpus_by_id = {item["id"]: item for item in corpus_items}

    cond_a = json.loads(args.cond_a_json.read_text(encoding="utf-8"))
    cond_c = json.loads(args.cond_c_json.read_text(encoding="utf-8"))

    ref = RefereeProcess(args.referee_engine, core=str(args.core))
    replayed_a = 0
    replayed_c = 0
    try:
        for rec in cond_a["records"]:
            pid = rec["id"]
            st = rec["stats"]
            if st.get("verified") == "mate":
                row = pos_by_id[pid]
                ref.verify_line(
                    rec["rules"],
                    row["sfen"],
                    [],
                    rec["moves"],
                    None,
                    f"cond-a {pid}",
                )
                replayed_a += 1

        for hm, recs in cond_c["by_hash"].items():
            for rec in recs:
                pid = rec["id"]
                st = rec["stats"]
                if "error" in st:
                    continue
                if st.get("verified") == "mate":
                    item = corpus_by_id[pid]
                    sfen = (
                        item.get("base_sfen")
                        if "base_sfen" in item
                        else item.get("sfen")
                    )
                    ref.verify_line(
                        rec["rules"],
                        sfen,
                        item.get("moves", []),
                        rec["moves"],
                        None,
                        f"cond-c({hm}MiB) {pid}",
                    )
                    replayed_c += 1
    finally:
        ref.close()

    args.out_dir.mkdir(parents=True, exist_ok=True)
    # Write SFEN-free CSVs for cond-a and cond-c
    a_fields = ["id", "limit", *STAT_16_KEYS, "answer_len", "moves"]
    with (args.out_dir / "cond-a-256mib.csv").open("w", encoding="utf-8", newline="") as fh:
        w = csv.DictWriter(fh, fieldnames=a_fields)
        w.writeheader()
        for rec in cond_a["records"]:
            st = rec["stats"]
            row_out = {"id": rec["id"], "limit": rec["limit"]}
            for k in STAT_16_KEYS:
                row_out[k] = st[k]
            row_out["answer_len"] = len(rec["moves"])
            row_out["moves"] = " ".join(rec["moves"])
            w.writerow(row_out)

    c_fields = ["id", "rules", "error", *STAT_16_KEYS, "answer_len", "moves"]
    for hm, recs in cond_c["by_hash"].items():
        with (args.out_dir / f"cond-c-{hm}mib.csv").open(
            "w", encoding="utf-8", newline=""
        ) as fh:
            w = csv.DictWriter(fh, fieldnames=c_fields)
            w.writeheader()
            for rec in recs:
                st = rec["stats"]
                row_out: dict[str, str | int] = {"id": rec["id"], "rules": rec["rules"]}
                if "error" in st:
                    row_out["error"] = st["error"]
                    for k in STAT_16_KEYS:
                        row_out[k] = ""
                else:
                    row_out["error"] = ""
                    for k in STAT_16_KEYS:
                        row_out[k] = st[k]
                row_out["answer_len"] = len(rec["moves"])
                row_out["moves"] = " ".join(rec["moves"])
                w.writerow(row_out)

    print(
        f"Verified referee replay on cond-a ({replayed_a} mates) and cond-c ({replayed_c} mates)!"
    )
    return 0


def run_engine_session(
    binary: Path,
    eval_file: Path,
    hash_mib: int,
    core: str,
    rules: str,
    goal: str,
    sfen: str | None,
    base_moves: list[str],
    go_cmd: str,
    pid: str,
) -> tuple[list[str], int]:
    proc = subprocess.Popen(
        ["taskset", "-c", core, str(binary), "--protocol", "usi"],
        stdin=subprocess.PIPE,
        stdout=subprocess.PIPE,
        stderr=subprocess.PIPE,
        text=True,
        bufsize=1,
    )

    def send(cmd: str) -> None:
        assert proc.stdin is not None
        proc.stdin.write(cmd + "\n")
        proc.stdin.flush()

    def read_until(prefix: str, ctx: str) -> list[str]:
        assert proc.stdout is not None
        lines: list[str] = []
        while True:
            line = proc.stdout.readline()
            if not line:
                err = proc.stderr.read() if proc.stderr else ""
                raise RuntimeError(f"{pid}: EOF during {ctx}; stderr={err}")
            s = line.rstrip("\r\n")
            if s.startswith("info string error:") or s.startswith("error"):
                raise RuntimeError(f"{pid}: engine error during {ctx}: {s}")
            lines.append(s)
            if s == prefix or s.startswith(prefix + " "):
                return lines

    try:
        send("usi")
        read_until("usiok", "usi")
        send(f"setoption name RuleSet value {rules}")
        send(f"setoption name USI_Hash value {hash_mib}")
        send(f"setoption name EvalFile value {eval_file}")
        send(f"setoption name MateGoal value {goal}")
        send("isready")
        read_until("readyok", "isready")
        send("usinewgame")
        pos_cmd = f"position sfen {sfen}" if sfen else "position startpos"
        if base_moves:
            pos_cmd += " moves " + " ".join(base_moves)
        send(pos_cmd)
        t0 = time.perf_counter_ns()
        send(go_cmd)
        lines = read_until("checkmate", "go mate")
        wall_us = (time.perf_counter_ns() - t0) // 1_000
        send("quit")
        proc.wait(timeout=5)
        return lines, wall_us
    finally:
        if proc.poll() is None:
            proc.kill()


def cmd_cond_c2(args: argparse.Namespace) -> int:
    corpus_data = json.loads(args.corpus.read_text(encoding="utf-8"))
    items = corpus_data["positions"] if isinstance(corpus_data, dict) else corpus_data
    referee_bin = args.referee_engine or args.engine
    go_cmd = f"go mate infinite nodes {args.nodes}"

    core_list = [c.strip() for c in args.cores.split(",") if c.strip()]
    cores_q: queue.Queue[str] = queue.Queue()
    for c in core_list:
        cores_q.put(c)

    def solve_one(item: dict) -> dict:
        core = cores_q.get()
        pid = item["id"]
        rules = item["rules"]
        sfen = item.get("base_sfen") if "base_sfen" in item else item.get("sfen")
        base_moves = item.get("moves", [])
        try:
            lines, wall_us = run_engine_session(
                args.engine,
                args.eval_file,
                args.hash_mib,
                core,
                rules,
                "shortest",
                sfen,
                base_moves,
                go_cmd,
                pid,
            )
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
            if cook_lines:
                raise RuntimeError(f"{pid}: unexpected mate-cook in shortest mode")
            if len(stats_lines) != 1:
                raise RuntimeError(f"{pid}: expected 1 mate-stats line")
            stats = parse_mate_stats(stats_lines[0])
            checkmate = lines[-1]
            tokens = checkmate.split()[1:]
            has_moves = tokens not in (["nomate"], ["timeout"], ["notimplemented"])
            moves = tokens if has_moves else []

            if "error" in stats:
                return {
                    "id": pid,
                    "rules": rules,
                    "error": stats["error"],
                    "verified": None,
                    "shortest_status": None,
                    "shortest_plies": None,
                    "line_status": None,
                    "shortest_reason": None,
                    "exists_visits": None,
                    "shortest_visits": None,
                    "main_line_visits": None,
                    "stats": stats,
                    "wall_us": wall_us,
                    "moves": [],
                }

            if int(stats["contradictions"]) != 0 or stats["reason"] == "contradiction":
                raise RuntimeError(f"{pid}: contradiction in {stats_lines[0]}")
            shortest = (
                parse_mate_shortest(shortest_lines[0]) if shortest_lines else None
            )
            if shortest and shortest.get("reason") == "contradiction":
                raise RuntimeError(f"{pid}: shortest contradiction")

            if stats["verified"] == "mate":
                if shortest is None or len(shortest_lines) != 1:
                    raise RuntimeError(f"{pid}: missing mate-shortest line")
                ref = RefereeProcess(referee_bin, core=core)
                try:
                    ref.verify_line(
                        rules,
                        sfen,
                        base_moves,
                        moves,
                        int(shortest["plies"]),
                        f"cond-c2 {pid}",
                    )
                finally:
                    ref.close()

            stage_first: dict[str, dict] = {}
            for st in stages:
                name = str(st["name"])
                if name not in stage_first:
                    stage_first[name] = st

            return {
                "id": pid,
                "rules": rules,
                "error": None,
                "verified": stats["verified"],
                "shortest_status": shortest["status"] if shortest else None,
                "shortest_plies": shortest["plies"] if shortest else None,
                "line_status": shortest["line"] if shortest else None,
                "shortest_reason": shortest.get("reason") if shortest else stats["reason"],
                "exists_visits": stage_first.get("exists", {}).get("visits"),
                "shortest_visits": stage_first.get("shortest", {}).get("visits"),
                "main_line_visits": stage_first.get("main_line", {}).get("visits"),
                "stats": stats,
                "wall_us": wall_us,
                "moves": moves,
            }
        finally:
            cores_q.put(core)

    t0 = time.monotonic()
    with ThreadPoolExecutor(max_workers=len(core_list)) as pool:
        records = list(pool.map(solve_one, items))
    wall_s = time.monotonic() - t0

    regular = [r for r in records if r["error"] is None]
    summary = {
        "total": len(records),
        "regular": len(regular),
        "unsupported": len(records) - len(regular),
        "verified_counts": dict(Counter(r["verified"] for r in regular)),
        "shortest_exact": sum(1 for r in regular if r["shortest_status"] == "exact"),
        "main_line_restored": sum(1 for r in regular if r["line_status"] == "restored"),
        "contradictions": sum(int(r["stats"]["contradictions"]) for r in regular),
        "visits_total": sum(int(r["stats"]["visits"]) for r in regular),
        "wall_s": wall_s,
    }
    print(f"Condition C2 summary: {json.dumps(summary, ensure_ascii=False)}")

    args.out_json.parent.mkdir(parents=True, exist_ok=True)
    args.out_json.write_text(
        json.dumps({"summary": summary, "records": records}, indent=2, ensure_ascii=False),
        encoding="utf-8",
    )

    if args.out_csv:
        args.out_csv.parent.mkdir(parents=True, exist_ok=True)
        fields = [
            "id",
            "rules",
            "error",
            "verified",
            "shortest_status",
            "shortest_plies",
            "line_status",
            "shortest_reason",
            "exists_visits",
            "shortest_visits",
            "main_line_visits",
            "visits",
            "nodes",
            "research_nodes",
            "verifier_positions",
            "store_failures",
            "researches",
            "contradictions",
            "reuses",
            "total_us",
            "moves",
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
            "total_us",
        )
        with args.out_csv.open("w", encoding="utf-8", newline="") as fh:
            w = csv.DictWriter(fh, fieldnames=fields)
            w.writeheader()
            for r in records:
                row_out: dict[str, str | int] = {}
                st = r["stats"]
                for k in fields:
                    if k in stat_cols:
                        row_out[k] = "" if "error" in st else st[k]
                    elif k == "moves":
                        row_out[k] = " ".join(r["moves"])
                    else:
                        v = r.get(k)
                        row_out[k] = "" if v is None else v
                w.writerow(row_out)
    return 0


def cmd_solve(args: argparse.Namespace) -> int:
    all_rows = list(
        csv.DictReader(args.problems.open("r", encoding="utf-8", newline=""))
    )
    by_id = {r["id"]: r for r in all_rows}
    if args.problem_set == "long5":
        rows = [by_id[pid] for pid in LONG_5]
    elif args.problem_set == "m121":
        rows = [
            r
            for r in all_rows
            if r["noted_unsolvable"] == "False" and r["id"] != "kh01"
        ]
        assert len(rows) == 121
    else:
        raise ValueError(args.problem_set)

    if (args.nodes is None) == (args.time_ms is None):
        raise RuntimeError("specify exactly one of --nodes or --time-ms")
    go_cmd = (
        f"go mate infinite nodes {args.nodes}"
        if args.nodes is not None
        else f"go mate {args.time_ms}"
    )
    referee_bin = args.referee_engine or args.engine

    core_list = [c.strip() for c in args.cores.split(",") if c.strip()]
    cores_q: queue.Queue[str] = queue.Queue()
    for c in core_list:
        cores_q.put(c)

    def solve_one(row: dict[str, str]) -> dict:
        core = cores_q.get()
        pid = row["id"]
        sfen = row["sfen"]
        coll_plies = int(row["limit"])
        try:
            lines, wall_us = run_engine_session(
                args.engine,
                args.eval_file,
                args.hash_mib,
                core,
                args.rules,
                args.goal,
                sfen,
                [],
                go_cmd,
                pid,
            )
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

            checkmate = lines[-1]
            tokens = checkmate.split()[1:]
            has_moves = tokens not in (["nomate"], ["timeout"], ["notimplemented"])
            moves = tokens if has_moves else []

            if stats["verified"] == "mate":
                assert shortest is not None
                ref = RefereeProcess(referee_bin, core=core)
                try:
                    ref.verify_line(
                        args.rules,
                        sfen,
                        [],
                        moves,
                        int(shortest["plies"]),
                        f"{pid} checkmate",
                    )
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
                            cook_moves[:p] != moves[:p]
                            or cook_moves[p] != cook["move"]
                            or cook_moves[p] == moves[p]
                        ):
                            raise RuntimeError(
                                f"{pid}: invalid cook divergence at ply {p}"
                            )
                        ref.verify_line(
                            args.rules,
                            sfen,
                            [],
                            cook_moves,
                            cook_plies,
                            f"{pid} cook",
                        )
                finally:
                    ref.close()

            stage_first: dict[str, dict] = {}
            upper_count = 0
            for st in stages:
                name = str(st["name"])
                if name == "upper":
                    upper_count += 1
                if name not in stage_first:
                    stage_first[name] = st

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

            rec = {
                "id": pid,
                "collection_plies": coll_plies,
                "verified": stats["verified"],
                "initial_upper_plies": stage_first.get("exists", {}).get("plies"),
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
            }
            print(
                f"[{pid}] coll={coll_plies} shortest={rec['shortest_status']}:{rec['shortest_plies']} "
                f"line={rec['line_status']} cook={rec['cook_status']} "
                f"s3={s3_visits} total={total_visits} total_s={int(stats['total_us'])/1e6:.2f}s",
                flush=True,
            )
            return rec
        finally:
            cores_q.put(core)

    t0 = time.monotonic()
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
    args.out_json.write_text(
        json.dumps({"summary": summary, "records": records}, indent=2, ensure_ascii=False),
        encoding="utf-8",
    )

    if args.out_csv:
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


def assert_12_match(curr_list: list[dict], base_list: list[dict], label: str) -> None:
    base_by_id = {r["id"]: r for r in base_list}
    if len(curr_list) != len(base_list):
        raise RuntimeError(f"{label}: length mismatch")
    for rec in curr_list:
        pid = rec["id"]
        base = base_by_id[pid]
        if rec["checkmate"] != base["checkmate"]:
            raise RuntimeError(
                f"{label} {pid}: checkmate {rec['checkmate']} != {base['checkmate']}"
            )
        cs, bs = rec["stats"], base["stats"]
        if "error" in cs or "error" in bs:
            if cs != bs:
                raise RuntimeError(f"{label} {pid}: error {cs} != {bs}")
            continue
        for k in DETERMINISTIC_12_KEYS:
            if cs[k] != bs[k]:
                raise RuntimeError(f"{label} {pid}: {k} {cs[k]} != {bs[k]}")


def cmd_verify_criteria(args: argparse.Namespace) -> int:
    load = lambda p: json.loads(p.read_text(encoding="utf-8"))
    by_id = lambda d: {r["id"]: r for r in d["records"]}

    base_a = load(args.base_a)
    cand_a_def = load(args.cand_a_default)
    cand_a_any = load(args.cand_a_any)
    base_c = load(args.base_c)
    cand_c_def = load(args.cand_c_default)
    cand_c_any = load(args.cand_c_any)

    # 項目3: 条件A・条件Cの全問一致（返した手順と所要時間を除く12項目）
    assert_12_match(cand_a_def["records"], base_a["records"], "Cond A default")
    assert_12_match(cand_a_any["records"], base_a["records"], "Cond A any")
    for hm in ("256", "16"):
        assert_12_match(
            cand_c_def["by_hash"][hm], base_c["by_hash"][hm], f"Cond C({hm}) default"
        )
        assert_12_match(
            cand_c_any["by_hash"][hm], base_c["by_hash"][hm], f"Cond C({hm}) any"
        )

    base_c2 = by_id(load(args.base_c2))
    cand_c2 = by_id(load(args.cand_c2))
    base_l = by_id(load(args.base_l))
    cand_l = by_id(load(args.cand_l))
    base_m = by_id(load(args.base_m))
    cand_m = by_id(load(args.cand_m))
    base_t = by_id(load(args.base_t))
    cand_t = by_id(load(args.cand_t))

    # 項目2: 全条件で contradictions == 0（審判での手順再生は各測定時に全件検証済み）
    contradictions_total = 0
    for rec in [
        *cand_a_def["records"],
        *cand_a_any["records"],
        *cand_c_def["by_hash"]["256"],
        *cand_c_def["by_hash"]["16"],
        *cand_c_any["by_hash"]["256"],
        *cand_c_any["by_hash"]["16"],
        *cand_c2.values(),
        *cand_l.values(),
        *cand_m.values(),
        *cand_t.values(),
    ]:
        st = rec["stats"]
        if "error" not in st:
            contradictions_total += int(st["contradictions"])
    if contradictions_total != 0:
        raise RuntimeError(f"Criterion 2 failed: contradictions={contradictions_total}")

    # 項目4: 条件Mと条件C2で最短手数を確定した問題の集合・手数・shortest受理時点の累積訪問数が一致
    for label, bd, cd in (("Cond M", base_m, cand_m), ("Cond C2", base_c2, cand_c2)):
        b_exact = {k for k, r in bd.items() if r["shortest_status"] == "exact"}
        c_exact = {k for k, r in cd.items() if r["shortest_status"] == "exact"}
        if b_exact != c_exact:
            raise RuntimeError(
                f"Criterion 4 ({label}): exact set mismatch {b_exact ^ c_exact}"
            )
        for k in sorted(b_exact):
            if bd[k]["shortest_plies"] != cd[k]["shortest_plies"]:
                raise RuntimeError(f"Criterion 4 ({label}) {k}: plies mismatch")
            if bd[k]["shortest_visits"] != cd[k]["shortest_visits"]:
                raise RuntimeError(
                    f"Criterion 4 ({label}) {k}: shortest_visits {bd[k]['shortest_visits']} != {cd[k]['shortest_visits']}"
                )

    # 項目5: 条件Mの本手順復元（基準の全問を含む118問以上）
    base_m_rest = {k for k, r in base_m.items() if r["line_status"] == "restored"}
    cand_m_rest = {k for k, r in cand_m.items() if r["line_status"] == "restored"}
    if not base_m_rest.issubset(cand_m_rest) or len(cand_m_rest) < 118:
        raise RuntimeError(
            f"Criterion 5 failed: base={len(base_m_rest)}, cand={len(cand_m_rest)}, lost={base_m_rest - cand_m_rest}"
        )

    # 項目6: 条件Lの5問全復元、各問の工程3訪問数 < 上限、合計 <= 5,000万
    crit6_per_problem = {}
    s3_sum_l = 0
    for pid in LONG_5:
        r = cand_l[pid]
        if r["line_status"] != "restored":
            raise RuntimeError(f"Criterion 6 failed: {pid} not restored")
        s3 = int(r["stage3_visits"])
        if not (s3 < CRIT6_CAPS[pid]):
            raise RuntimeError(
                f"Criterion 6 failed: {pid} stage3_visits {s3} >= {CRIT6_CAPS[pid]}"
            )
        s3_sum_l += s3
        crit6_per_problem[pid] = {
            "shortest_plies": r["shortest_plies"],
            "base_stage3_visits": int(base_l[pid]["stage3_visits"]),
            "cand_stage3_visits": s3,
            "cap": CRIT6_CAPS[pid],
            "cand_main_line_visits": r["main_line_visits"],
            "cand_total_visits": r["stats"]["visits"],
        }
    if s3_sum_l > CRIT6_TOTAL_CAP:
        raise RuntimeError(f"Criterion 6 failed: sum {s3_sum_l} > {CRIT6_TOTAL_CAP}")

    # 項目7: 条件Tで基準の5分以内復元をすべて含み、長手数5問中4問以上復元
    base_t_rest = {k for k, r in base_t.items() if r["line_status"] == "restored"}
    cand_t_rest = {k for k, r in cand_t.items() if r["line_status"] == "restored"}
    long5_t = [pid for pid in LONG_5 if pid in cand_t_rest]
    if not base_t_rest.issubset(cand_t_rest) or len(long5_t) < 4:
        raise RuntimeError(
            f"Criterion 7 failed: lost={base_t_rest - cand_t_rest}, long5={long5_t}"
        )

    # 項目8: 条件C2で基準が復元した全局面で変更後も復元
    base_c2_rest = {k for k, r in base_c2.items() if r["line_status"] == "restored"}
    cand_c2_rest = {k for k, r in cand_c2.items() if r["line_status"] == "restored"}
    if not base_c2_rest.issubset(cand_c2_rest):
        raise RuntimeError(
            f"Criterion 8 failed: lost={sorted(base_c2_rest - cand_c2_rest)}"
        )

    # 項目9: 条件Mの本手順一致問題での余詰一致、異なる問題の差分、新規復元問題の手順と余詰
    both_m = sorted(base_m_rest & cand_m_rest)
    same_m = []
    diff_m = []
    for pid in both_m:
        bm = base_m[pid]["moves"]
        cm = cand_m[pid]["moves"]
        bc = base_m[pid]["cook_status"]
        cc = cand_m[pid]["cook_status"]
        if bm == cm:
            same_m.append(pid)
            if bc in ("found", "none") and bc != cc:
                raise RuntimeError(
                    f"Criterion 9 failed on {pid}: same main line but cook {bc} -> {cc}"
                )
        else:
            fd = next(i for i, (a, b) in enumerate(zip(bm, cm)) if a != b)
            diff_m.append(
                {
                    "id": pid,
                    "first_diff_ply_0based": fd,
                    "base_move": bm[fd],
                    "cand_move": cm[fd],
                    "base_cook_status": bc,
                    "cand_cook_status": cc,
                }
            )
    gained_m = [
        {
            "id": pid,
            "shortest_plies": cand_m[pid]["shortest_plies"],
            "cook_status": cand_m[pid]["cook_status"],
            "cook_ply": cand_m[pid]["cook_ply"],
            "cook_move": cand_m[pid]["cook_move"],
            "cook_plies": cand_m[pid]["cook_plies"],
            "moves": " ".join(cand_m[pid]["moves"]),
        }
        for pid in sorted(cand_m_rest - base_m_rest)
    ]

    report = {
        "all_criteria_2_to_9_passed": True,
        "criterion_2_contradictions": contradictions_total,
        "criterion_3_cond_a_c_exact_12_match": True,
        "criterion_4": {
            "cond_m_exact_count": len(
                [1 for r in cand_m.values() if r["shortest_status"] == "exact"]
            ),
            "cond_c2_exact_count": len(
                [1 for r in cand_c2.values() if r["shortest_status"] == "exact"]
            ),
        },
        "criterion_5_cond_m": {
            "base_restored": len(base_m_rest),
            "cand_restored": len(cand_m_rest),
            "gained_ids": sorted(cand_m_rest - base_m_rest),
        },
        "criterion_6_cond_l": {
            "stage3_visits_sum": s3_sum_l,
            "base_stage3_visits_sum": sum(
                int(base_l[p]["stage3_visits"]) for p in LONG_5
            ),
            "per_problem": crit6_per_problem,
        },
        "criterion_7_cond_t": {
            "base_restored": len(base_t_rest),
            "cand_restored": len(cand_t_rest),
            "long5_restored_ids": long5_t,
            "gained_ids": sorted(cand_t_rest - base_t_rest),
        },
        "criterion_8_cond_c2": {
            "base_restored": len(base_c2_rest),
            "cand_restored": len(cand_c2_rest),
            "gained_ids": sorted(cand_c2_rest - base_c2_rest),
        },
        "criterion_9_cond_m": {
            "both_restored": len(both_m),
            "same_main_line": len(same_m),
            "diff_main_line": diff_m,
            "newly_restored": gained_m,
        },
    }
    args.out_json.parent.mkdir(parents=True, exist_ok=True)
    args.out_json.write_text(
        json.dumps(report, indent=2, ensure_ascii=False), encoding="utf-8"
    )
    print(json.dumps(report, indent=2, ensure_ascii=False))
    return 0


def build_parser() -> argparse.ArgumentParser:
    p = argparse.ArgumentParser(description=__doc__)
    sub = p.add_subparsers(dest="cmd", required=True)

    vac = sub.add_parser("verify-cond-ac")
    vac.add_argument("--referee-engine", type=Path, required=True)
    vac.add_argument("--positions", type=Path, required=True)
    vac.add_argument("--corpus", type=Path, required=True)
    vac.add_argument("--cond-a-json", type=Path, required=True)
    vac.add_argument("--cond-c-json", type=Path, required=True)
    vac.add_argument("--core", type=int, default=0)
    vac.add_argument("--out-dir", type=Path, required=True)

    cc2 = sub.add_parser("cond-c2")
    cc2.add_argument("--engine", type=Path, required=True)
    cc2.add_argument("--referee-engine", type=Path, default=None)
    cc2.add_argument("--eval-file", type=Path, required=True)
    cc2.add_argument("--corpus", type=Path, required=True)
    cc2.add_argument("--hash-mib", type=int, default=256)
    cc2.add_argument("--nodes", type=int, default=200000)
    cc2.add_argument("--cores", default="0,1,2,3,4,5,6,7")
    cc2.add_argument("--out-csv", type=Path, default=None)
    cc2.add_argument("--out-json", type=Path, required=True)

    slv = sub.add_parser("solve")
    slv.add_argument("--engine", type=Path, required=True)
    slv.add_argument("--referee-engine", type=Path, default=None)
    slv.add_argument("--eval-file", type=Path, required=True)
    slv.add_argument("--problems", type=Path, required=True)
    slv.add_argument(
        "--set", dest="problem_set", choices=["long5", "m121"], required=True
    )
    slv.add_argument("--rules", default="JCSA")
    slv.add_argument("--hash-mib", type=int, default=1024)
    slv.add_argument("--goal", default="shortest_and_cooks")
    slv.add_argument("--nodes", type=int, default=None)
    slv.add_argument("--time-ms", type=int, default=None)
    slv.add_argument("--cores", required=True)
    slv.add_argument("--out-csv", type=Path, default=None)
    slv.add_argument("--out-json", type=Path, required=True)

    vc = sub.add_parser("verify-criteria")
    vc.add_argument("--base-a", type=Path, required=True)
    vc.add_argument("--cand-a-default", type=Path, required=True)
    vc.add_argument("--cand-a-any", type=Path, required=True)
    vc.add_argument("--base-c", type=Path, required=True)
    vc.add_argument("--cand-c-default", type=Path, required=True)
    vc.add_argument("--cand-c-any", type=Path, required=True)
    vc.add_argument("--base-c2", type=Path, required=True)
    vc.add_argument("--cand-c2", type=Path, required=True)
    vc.add_argument("--base-l", type=Path, required=True)
    vc.add_argument("--cand-l", type=Path, required=True)
    vc.add_argument("--base-m", type=Path, required=True)
    vc.add_argument("--cand-m", type=Path, required=True)
    vc.add_argument("--base-t", type=Path, required=True)
    vc.add_argument("--cand-t", type=Path, required=True)
    vc.add_argument("--out-json", type=Path, required=True)

    return p


def main() -> int:
    args = build_parser().parse_args()
    if args.cmd == "verify-cond-ac":
        return cmd_verify_cond_ac(args)
    if args.cmd == "cond-c2":
        return cmd_cond_c2(args)
    if args.cmd == "solve":
        return cmd_solve(args)
    if args.cmd == "verify-criteria":
        return cmd_verify_criteria(args)
    raise AssertionError(args.cmd)


if __name__ == "__main__":
    raise SystemExit(main())
