#!/usr/bin/env python3
"""段階検証（フェーズ4）および最終測定・完了条件検証スクリプト（mate-search-long-mates）。

設計書 `docs/plans/mate-search-long-mates.md` の「検証 > 測定」節と「完了条件」節（項目2〜9）に従い、
各条件（S, V, N, A, B, C, D, C2, L, M, T）を実行し、返された詰み手順および余詰手順をすべて
別プロセスの審判（USIの `position` と `state`）で再生検証して、SFENを含まないCSVとJSONを書き出す。

サブコマンド:
- `run`: 指定した条件（`cond-s`, `cond-v`, `cond-n`, `cond-a`, `cond-b`, `cond-c`, `cond-d`,
  `cond-c2`, `cond-l`, `cond-m`, `cond-t`）を実行し、CSVとJSONを出力する。
- `verify`: フェーズ4の部分検証（`--mode phase4`）またはフェーズ5の全完了条件検証（`--mode final`）を
  実行し、結果サマリJSONを書き出す。
"""

from __future__ import annotations

import argparse
import csv
import json
import os
import queue
import subprocess
import time
from collections import Counter
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

LONG_5: tuple[str, ...] = ("kh31", "sm48", "sns09", "sns21", "sm44")
PHASE0_PROTO2_COND_N_BASELINE: dict[str, str] = {
    "tumechu10": "mate",
    "tumechu20": "mate",
    "tumechu30": "mate",
    "tumechu70": "mate",
    "tumechu90": "mate",
}
THRESHOLD_240S_US = 240_000_000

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
    """探索とは別のプロセスでUSIの `position` と `state` により手順を再生検証する審判。"""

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

        self.send("usinewgame")
        if base_moves:
            self.send(f"{pos_base} moves {' '.join(base_moves)}")
        else:
            self.send(pos_base)
        self.send("state")
        st_root = self.read_until("state", f"{label} root")
        if not st_root.endswith(" status ongoing"):
            raise RuntimeError(f"{label}: root is not ongoing: {st_root}")
        root_tokens = st_root.split()
        status_idx = root_tokens.index("status")
        turn_tok = root_tokens[status_idx - 1]
        if turn_tok not in ("b", "w"):
            raise RuntimeError(f"{label}: unexpected turn token in {st_root}")
        attacker_color = "black" if turn_tok == "b" else "white"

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


def run_fresh_session(
    binary: Path,
    eval_file: Path,
    core: str,
    rules: str,
    hash_mib: int | None,
    goal: str | None,
    sfen: str | None,
    base_moves: list[str],
    go_cmd: str,
    pid: str,
) -> tuple[list[str], int]:
    """1試行ごとに新規プロセスを起動して1問を解く（条件S・B・D・L・M・T向け）。"""
    proc = subprocess.Popen(
        ["taskset", "-c", str(core), str(binary), "--protocol", "usi"],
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
        out: list[str] = []
        while True:
            line = proc.stdout.readline()
            if not line:
                err = proc.stderr.read() if proc.stderr else ""
                raise RuntimeError(f"{pid}: EOF during {ctx}; stderr={err}")
            s = line.rstrip("\r\n")
            if s.startswith("info string error:") or s.startswith("error"):
                raise RuntimeError(f"{pid}: engine error during {ctx}: {s}")
            out.append(s)
            if s == prefix or s.startswith(prefix + " "):
                return out

    try:
        send("usi")
        read_until("usiok", "usi")
        send(f"setoption name RuleSet value {rules}")
        if hash_mib is not None:
            # αβ側の常駐置換表による倍増を避けるため1 MiBでisready後に目的容量を設定（条件Sはhash_mib=Noneで完全既定値のまま）
            send("setoption name USI_Hash value 1")
        send(f"setoption name EvalFile value {eval_file}")
        if goal is not None:
            send(f"setoption name MateGoal value {goal}")
        send("isready")
        read_until("readyok", "isready")
        if hash_mib is not None and hash_mib != 1:
            send(f"setoption name USI_Hash value {hash_mib}")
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


class PersistentUsiSession:
    """短時間・訪問数打ち切りの多数局面条件（条件A・C・C2・V・N）向けの常駐ワーカー。"""

    def __init__(
        self,
        binary: Path,
        eval_file: Path,
        core: str,
        hash_mib: int,
        goal: str,
    ) -> None:
        self.proc = subprocess.Popen(
            ["taskset", "-c", str(core), str(binary), "--protocol", "usi"],
            stdin=subprocess.PIPE,
            stdout=subprocess.PIPE,
            stderr=subprocess.PIPE,
            text=True,
            bufsize=1,
        )
        self.current_rules = "JCSA"
        self.send("usi")
        self.read_until("usiok", "usi")
        self.send("setoption name RuleSet value JCSA")
        self.send("setoption name USI_Hash value 1")
        self.send(f"setoption name EvalFile value {eval_file}")
        self.send(f"setoption name MateGoal value {goal}")
        self.send("isready")
        self.read_until("readyok", "isready")
        if hash_mib != 1:
            self.send(f"setoption name USI_Hash value {hash_mib}")

    def send(self, cmd: str) -> None:
        assert self.proc.stdin is not None
        self.proc.stdin.write(cmd + "\n")
        self.proc.stdin.flush()

    def read_until(self, prefix: str, ctx: str) -> list[str]:
        assert self.proc.stdout is not None
        out: list[str] = []
        while True:
            line = self.proc.stdout.readline()
            if not line:
                err = self.proc.stderr.read() if self.proc.stderr else ""
                raise RuntimeError(f"EOF during {ctx}; stderr={err}")
            s = line.rstrip("\r\n")
            if s.startswith("info string error:") or s.startswith("error"):
                raise RuntimeError(f"engine error during {ctx}: {s}")
            out.append(s)
            if s == prefix or s.startswith(prefix + " "):
                return out

    def solve(
        self,
        pid: str,
        rules: str,
        sfen: str | None,
        base_moves: list[str],
        go_cmd: str,
    ) -> tuple[list[str], int]:
        if rules != self.current_rules:
            self.send(f"setoption name RuleSet value {rules}")
            self.current_rules = rules
        self.send("usinewgame")
        pos_cmd = f"position sfen {sfen}" if sfen else "position startpos"
        if base_moves:
            pos_cmd += " moves " + " ".join(base_moves)
        self.send(pos_cmd)
        t0 = time.perf_counter_ns()
        self.send(go_cmd)
        lines = self.read_until("checkmate", f"{pid} go mate")
        wall_us = (time.perf_counter_ns() - t0) // 1_000
        return lines, wall_us

    def close(self) -> None:
        if self.proc.poll() is None:
            try:
                self.send("quit")
                self.proc.wait(timeout=5)
            except Exception:
                self.proc.kill()


def parse_and_verify_output(
    item: dict,
    hash_mib: int,
    goal: str,
    lines: list[str],
    wall_us: int,
    referee: RefereeProcess,
) -> dict:
    pid = item["id"]
    rules = item["rules"]
    sfen = item["sfen"]
    base_moves = item.get("moves", [])

    stages = [
        parse_mate_stage(l) for l in lines if l.startswith("info string mate-stage ")
    ]
    stats_lines = [l for l in lines if l.startswith("info string mate-stats ")]
    shortest_lines = [l for l in lines if l.startswith("info string mate-shortest ")]
    cook_lines = [l for l in lines if l.startswith("info string mate-cook ")]
    if len(stats_lines) != 1:
        raise RuntimeError(f"{pid}: expected 1 mate-stats line, got {stats_lines}")
    stats = parse_mate_stats(stats_lines[0])

    checkmate_line = lines[-1]
    tokens = checkmate_line.split()[1:]
    has_moves = tokens not in (["nomate"], ["timeout"], ["notimplemented"])
    moves = tokens if has_moves else []

    if "error" in stats:
        return {
            "id": pid,
            "rules": rules,
            "hash_mib": hash_mib,
            "error": stats["error"],
            "stats": stats,
            "research_node_ratio": None,
            "stages": [],
            "shortest": None,
            "cook": None,
            "moves": [],
            "cook_moves": [],
            "replay_verified": False,
            "cook_replay_verified": False,
            "wall_us": wall_us,
        }

    if int(stats["contradictions"]) != 0 or stats["reason"] == "contradiction":
        raise RuntimeError(f"{pid}: contradiction in {stats_lines[0]}")

    shortest = parse_mate_shortest(shortest_lines[0]) if shortest_lines else None
    cook = parse_mate_cook(cook_lines[0]) if cook_lines else None
    if shortest and shortest.get("reason") == "contradiction":
        raise RuntimeError(f"{pid}: shortest contradiction")
    if cook and cook.get("reason") == "contradiction":
        raise RuntimeError(f"{pid}: cook contradiction")

    replay_verified = False
    cook_replay_verified = False
    cook_moves: list[str] = []

    if stats["verified"] == "mate":
        expected_plies = int(shortest["plies"]) if shortest is not None else None
        referee.verify_line(
            rules, sfen, base_moves, moves, expected_plies, f"{pid}({hash_mib}MiB)"
        )
        replay_verified = True
        if cook is not None and cook["status"] == "found":
            cook_plies = int(cook["plies"])
            cook_limit = int(cook["limit"])
            if cook_plies > cook_limit:
                raise RuntimeError(f"{pid}: cook plies {cook_plies} > limit {cook_limit}")
            cook_moves = list(cook["moves"])  # type: ignore[arg-type]
            p = int(cook["ply"])
            if (
                cook_moves[:p] != moves[:p]
                or cook_moves[p] != cook["move"]
                or cook_moves[p] == moves[p]
            ):
                raise RuntimeError(f"{pid}: invalid cook divergence at ply {p}")
            referee.verify_line(
                rules,
                sfen,
                base_moves,
                cook_moves,
                cook_plies,
                f"{pid}({hash_mib}MiB) cook",
            )
            cook_replay_verified = True

    nodes_val = int(stats["nodes"])
    rnodes_val = int(stats["research_nodes"])
    ratio = (rnodes_val / nodes_val) if nodes_val > 0 else 0.0

    stage_first: dict[str, dict] = {}
    upper_updates = 0
    for st in stages:
        nm = str(st["name"])
        if nm == "upper":
            upper_updates += 1
        if nm not in stage_first:
            stage_first[nm] = st

    return {
        "id": pid,
        "rules": rules,
        "hash_mib": hash_mib,
        "error": None,
        "stats": stats,
        "research_node_ratio": ratio,
        "stages": stages,
        "stage_first": stage_first,
        "upper_updates": upper_updates,
        "shortest": shortest,
        "cook": cook,
        "moves": moves,
        "cook_moves": cook_moves,
        "replay_verified": replay_verified,
        "cook_replay_verified": cook_replay_verified,
        "wall_us": wall_us,
    }


def execute_batch(
    items: list[dict],
    binary: Path,
    referee_binary: Path,
    eval_file: Path,
    cores: list[str],
    hash_mib: int | None,
    effective_hash_mib: int,
    goal: str | None,
    effective_goal: str,
    go_cmd: str,
    fresh_per_item: bool,
) -> list[dict]:
    if fresh_per_item:
        cores_q: queue.Queue[str] = queue.Queue()
        for c in cores:
            cores_q.put(c)

        def run_one(idx_item: tuple[int, dict]) -> tuple[int, list[str], int]:
            idx, it = idx_item
            c = cores_q.get()
            try:
                lines, w_us = run_fresh_session(
                    binary,
                    eval_file,
                    c,
                    it["rules"],
                    hash_mib,
                    goal,
                    it["sfen"],
                    it.get("moves", []),
                    go_cmd,
                    it["id"],
                )
                return idx, lines, w_us
            finally:
                cores_q.put(c)

        raw_out: list[tuple[int, list[str], int]] = []
        with ThreadPoolExecutor(max_workers=len(cores)) as ex:
            for tup in ex.map(run_one, enumerate(items)):
                raw_out.append(tup)
    else:
        workers = [
            PersistentUsiSession(binary, eval_file, c, effective_hash_mib, effective_goal)
            for c in cores
        ]
        wq: queue.Queue[PersistentUsiSession] = queue.Queue()
        for w in workers:
            wq.put(w)

        def run_one_p(idx_item: tuple[int, dict]) -> tuple[int, list[str], int]:
            idx, it = idx_item
            w = wq.get()
            try:
                lines, w_us = w.solve(
                    it["id"], it["rules"], it["sfen"], it.get("moves", []), go_cmd
                )
                return idx, lines, w_us
            finally:
                wq.put(w)

        raw_out = []
        try:
            with ThreadPoolExecutor(max_workers=len(cores)) as ex:
                for tup in ex.map(run_one_p, enumerate(items)):
                    raw_out.append(tup)
        finally:
            for w in workers:
                w.close()

    raw_out.sort(key=lambda t: t[0])
    ref = RefereeProcess(referee_binary, core=cores[0])
    records: list[dict] = []
    try:
        for it, (_, lines, w_us) in zip(items, raw_out, strict=True):
            rec = parse_and_verify_output(
                it, effective_hash_mib, effective_goal, lines, w_us, ref
            )
            records.append(rec)
    finally:
        ref.close()
    return records


def write_sfen_free_csv(out_csv: Path, records: list[dict], goal: str) -> None:
    out_csv.parent.mkdir(parents=True, exist_ok=True)
    fields = [
        "id",
        "rules",
        "hash_mib",
        "error",
        *STAT_16_KEYS,
        "research_node_ratio",
        "wall_us",
        "answer_len",
        "replay_verified",
    ]
    if goal in ("shortest", "shortest_and_cooks"):
        fields.extend(
            [
                "shortest_status",
                "shortest_plies",
                "line_status",
                "shortest_reason",
                "exists_visits",
                "exists_us",
                "shortest_visits",
                "shortest_us",
                "main_line_visits",
                "main_line_us",
            ]
        )
    if goal == "shortest_and_cooks":
        fields.extend(
            [
                "cooks_visits",
                "cooks_us",
                "cook_status",
                "cook_ply",
                "cook_move",
                "cook_plies",
                "cook_plies_status",
                "cook_line_status",
                "cook_reason",
                "cook_replay_verified",
                "cook_moves",
            ]
        )
    fields.append("moves")

    with out_csv.open("w", encoding="utf-8", newline="") as fh:
        w = csv.DictWriter(fh, fieldnames=fields)
        w.writeheader()
        for r in records:
            st = r["stats"]
            row: dict[str, str | int] = {
                "id": r["id"],
                "rules": r["rules"],
                "hash_mib": r["hash_mib"],
                "error": "" if r["error"] is None else r["error"],
                "wall_us": r["wall_us"],
                "answer_len": len(r["moves"]),
                "replay_verified": "true" if r["replay_verified"] else "false",
                "moves": " ".join(r["moves"]),
            }
            if r["error"] is not None:
                for k in STAT_16_KEYS:
                    row[k] = ""
                row["research_node_ratio"] = ""
            else:
                for k in STAT_16_KEYS:
                    row[k] = st[k]
                row["research_node_ratio"] = f"{r['research_node_ratio']:.6f}"

            if goal in ("shortest", "shortest_and_cooks"):
                sh = r.get("shortest")
                sf = r.get("stage_first", {})
                row["shortest_status"] = sh["status"] if sh else ""
                row["shortest_plies"] = sh["plies"] if sh else ""
                row["line_status"] = sh["line"] if sh else ""
                row["shortest_reason"] = sh.get("reason", "") if sh else ""
                row["exists_visits"] = sf.get("exists", {}).get("visits", "")
                row["exists_us"] = sf.get("exists", {}).get("time_us", "")
                row["shortest_visits"] = sf.get("shortest", {}).get("visits", "")
                row["shortest_us"] = sf.get("shortest", {}).get("time_us", "")
                row["main_line_visits"] = sf.get("main_line", {}).get("visits", "")
                row["main_line_us"] = sf.get("main_line", {}).get("time_us", "")

            if goal == "shortest_and_cooks":
                ck = r.get("cook")
                sf = r.get("stage_first", {})
                row["cooks_visits"] = sf.get("cooks", {}).get("visits", "")
                row["cooks_us"] = sf.get("cooks", {}).get("time_us", "")
                row["cook_status"] = ck["status"] if ck else ""
                row["cook_ply"] = ck.get("ply", "") if ck else ""
                row["cook_move"] = ck.get("move", "") if ck else ""
                row["cook_plies"] = ck.get("plies", "") if ck else ""
                row["cook_plies_status"] = ck.get("plies_status", "") if ck else ""
                row["cook_line_status"] = ck.get("line", "") if ck else ""
                row["cook_reason"] = ck.get("reason", "") if ck else ""
                row["cook_replay_verified"] = (
                    "true" if r["cook_replay_verified"] else "false"
                )
                row["cook_moves"] = " ".join(r["cook_moves"])
            w.writerow(row)


def summarize_records(records: list[dict]) -> dict:
    valid = [r for r in records if r["error"] is None]
    vc = Counter(r["stats"]["verified"] for r in valid)
    return {
        "total": len(records),
        "valid": len(valid),
        "errors": len(records) - len(valid),
        "verified_counts": dict(vc),
        "visits_total": sum(int(r["stats"]["visits"]) for r in valid),
        "nodes_total": sum(int(r["stats"]["nodes"]) for r in valid),
        "research_nodes_total": sum(int(r["stats"]["research_nodes"]) for r in valid),
        "store_failures_total": sum(int(r["stats"]["store_failures"]) for r in valid),
        "researches_total": sum(int(r["stats"]["researches"]) for r in valid),
        "contradictions_total": sum(int(r["stats"]["contradictions"]) for r in valid),
        "total_us_sum": sum(int(r["stats"]["total_us"]) for r in valid),
    }


def load_corpus_items(corpus_path: Path) -> list[dict]:
    cdata = json.loads(corpus_path.read_text(encoding="utf-8"))
    citems = cdata["positions"] if isinstance(cdata, dict) else cdata
    return [
        {
            "id": it["id"],
            "rules": it["rules"],
            "sfen": it.get("base_sfen", it.get("sfen")),
            "moves": it.get("moves", []),
        }
        for it in citems
    ]


def cmd_run(args: argparse.Namespace) -> int:
    cores = [c.strip() for c in args.cores.split(",") if c.strip()]
    ref_bin = args.referee_engine or args.engine
    cond = args.cond
    t0 = time.monotonic()

    if cond == "cond-s":
        matenro = json.loads(args.matenro_json.read_text(encoding="utf-8"))
        items = [
            {"id": f"trial_{i}", "rules": "JCSA", "sfen": matenro["sfen"], "moves": []}
            for i in range(1, args.trials + 1)
        ]
        # 試行ごとに新規プロセス、性能コア1個、USI_HashとMateGoalは完全既定値（setoptionを送らない）
        records = execute_batch(
            items,
            args.engine,
            ref_bin,
            args.eval_file,
            [cores[0]],
            hash_mib=None,
            effective_hash_mib=256,
            goal=None,
            effective_goal="any",
            go_cmd="go mate 60000",
            fresh_per_item=True,
        )
        write_sfen_free_csv(args.out_csv, records, "any")
        payload = {"cond": cond, "wall_s": time.monotonic() - t0, "summary": summarize_records(records), "records": records}

    elif cond == "cond-v":
        matenro = json.loads(args.matenro_json.read_text(encoding="utf-8"))
        all_recs: list[dict] = []
        by_hash: dict[str, dict] = {}
        for hm in (256, 64, 16):
            recs = execute_batch(
                [{"id": f"matenro_{hm}mib", "rules": "JCSA", "sfen": matenro["sfen"], "moves": []}],
                args.engine,
                ref_bin,
                args.eval_file,
                [cores[0]],
                hash_mib=hm,
                effective_hash_mib=hm,
                goal="any",
                effective_goal="any",
                go_cmd="go mate infinite nodes 10000000",
                fresh_per_item=True,
            )
            all_recs.extend(recs)
            by_hash[str(hm)] = recs[0]
        write_sfen_free_csv(args.out_csv, all_recs, "any")
        payload = {"cond": cond, "wall_s": time.monotonic() - t0, "by_hash": by_hash, "records": all_recs}

    elif cond == "cond-n":
        rows = list(csv.DictReader(args.long_problems.open("r", encoding="utf-8", newline="")))
        items = [{"id": r["id"], "rules": "JCSA", "sfen": r["sfen"], "moves": []} for r in rows]
        records = execute_batch(
            items, args.engine, ref_bin, args.eval_file, cores, 256, 256, "any", "any",
            "go mate infinite nodes 20000000", fresh_per_item=False,
        )
        write_sfen_free_csv(args.out_csv, records, "any")
        payload = {"cond": cond, "wall_s": time.monotonic() - t0, "summary": summarize_records(records), "records": records}

    elif cond == "cond-a":
        rows = list(csv.DictReader(args.positions.open("r", encoding="utf-8", newline="")))
        items = [{"id": r["id"], "rules": "JCSA", "sfen": r["sfen"], "moves": []} for r in rows]
        records = execute_batch(
            items, args.engine, ref_bin, args.eval_file, cores, 256, 256, "any", "any",
            "go mate infinite nodes 2000000", fresh_per_item=False,
        )
        write_sfen_free_csv(args.out_csv, records, "any")
        payload = {"cond": cond, "wall_s": time.monotonic() - t0, "summary": summarize_records(records), "records": records}

    elif cond in ("cond-b", "cond-d"):
        hm = 1024 if cond == "cond-b" else 16
        rows = list(csv.DictReader(args.problems.open("r", encoding="utf-8", newline="")))
        items = [{"id": r["id"], "rules": "JCSA", "sfen": r["sfen"], "moves": []} for r in rows]
        records = execute_batch(
            items, args.engine, ref_bin, args.eval_file, cores, hm, hm, "any", "any",
            "go mate 300000", fresh_per_item=True,
        )
        write_sfen_free_csv(args.out_csv, records, "any")
        payload = {"cond": cond, "wall_s": time.monotonic() - t0, "summary": summarize_records(records), "records": records}

    elif cond == "cond-c":
        items = load_corpus_items(args.corpus)
        by_hash_c: dict[str, list[dict]] = {}
        for hm in (256, 16):
            recs = execute_batch(
                items, args.engine, ref_bin, args.eval_file, cores, hm, hm, "any", "any",
                "go mate infinite nodes 200000", fresh_per_item=False,
            )
            by_hash_c[str(hm)] = recs
            csv_p = args.out_csv.parent / f"{args.out_csv.stem}-{hm}mib.csv"
            write_sfen_free_csv(csv_p, recs, "any")
        payload = {
            "cond": cond,
            "wall_s": time.monotonic() - t0,
            "summary_256": summarize_records(by_hash_c["256"]),
            "summary_16": summarize_records(by_hash_c["16"]),
            "by_hash": by_hash_c,
        }

    elif cond == "cond-c2":
        items = load_corpus_items(args.corpus)
        records = execute_batch(
            items, args.engine, ref_bin, args.eval_file, cores, 256, 256, "shortest", "shortest",
            "go mate infinite nodes 200000", fresh_per_item=False,
        )
        write_sfen_free_csv(args.out_csv, records, "shortest")
        payload = {"cond": cond, "wall_s": time.monotonic() - t0, "summary": summarize_records(records), "records": records}

    elif cond == "cond-l":
        rows = list(csv.DictReader(args.problems.open("r", encoding="utf-8", newline="")))
        by_id = {r["id"]: r for r in rows}
        items = [{"id": pid, "rules": "JCSA", "sfen": by_id[pid]["sfen"], "moves": []} for pid in LONG_5]
        records = execute_batch(
            items, args.engine, ref_bin, args.eval_file, cores, 1024, 1024,
            "shortest_and_cooks", "shortest_and_cooks",
            "go mate infinite nodes 300000000", fresh_per_item=True,
        )
        write_sfen_free_csv(args.out_csv, records, "shortest_and_cooks")
        payload = {"cond": cond, "wall_s": time.monotonic() - t0, "summary": summarize_records(records), "records": records}

    elif cond in ("cond-m", "cond-t"):
        rows = [
            r
            for r in csv.DictReader(args.problems.open("r", encoding="utf-8", newline=""))
            if r["noted_unsolvable"] == "False" and r["id"] != "kh01"
        ]
        assert len(rows) == 121
        items = [{"id": r["id"], "rules": "JCSA", "sfen": r["sfen"], "moves": []} for r in rows]
        go_cmd = "go mate infinite nodes 60000000" if cond == "cond-m" else "go mate 300000"
        records = execute_batch(
            items, args.engine, ref_bin, args.eval_file, cores, 1024, 1024,
            "shortest_and_cooks", "shortest_and_cooks",
            go_cmd, fresh_per_item=True,
        )
        write_sfen_free_csv(args.out_csv, records, "shortest_and_cooks")
        payload = {"cond": cond, "wall_s": time.monotonic() - t0, "summary": summarize_records(records), "records": records}
    else:
        raise ValueError(cond)

    args.out_json.parent.mkdir(parents=True, exist_ok=True)
    args.out_json.write_text(json.dumps(payload, indent=2, ensure_ascii=False), encoding="utf-8")
    print(f"Finished {cond} in {payload['wall_s']:.2f}s")
    return 0


def check_retention(base_recs: list[dict], cand_recs: list[dict], label: str) -> dict:
    b_map = {r["id"]: r for r in base_recs}
    c_map = {r["id"]: r for r in cand_recs}
    lost: list[str] = []
    flipped: list[str] = []
    gained: list[str] = []
    base_decided = 0
    cand_decided = 0
    for pid, br in b_map.items():
        cr = c_map[pid]
        if br["error"] is not None or cr["error"] is not None:
            if br["error"] != cr["error"]:
                raise RuntimeError(f"{label} {pid}: error mismatch")
            continue
        bv = br["stats"]["verified"]
        cv = cr["stats"]["verified"]
        if bv in ("mate", "nomate"):
            base_decided += 1
            if cv != bv:
                lost.append(f"{pid}: {bv} -> {cv}")
        if cv in ("mate", "nomate"):
            cand_decided += 1
            if bv not in ("mate", "nomate"):
                gained.append(f"{pid}: {bv} -> {cv}")
        if bv in ("mate", "nomate") and cv in ("mate", "nomate") and bv != cv:
            flipped.append(f"{pid}: {bv} -> {cv}")
    return {
        "label": label,
        "base_decided": base_decided,
        "cand_decided": cand_decided,
        "lost": lost,
        "flipped": flipped,
        "gained": gained,
        "passed": len(lost) == 0 and len(flipped) == 0,
    }


def check_timed_retention_240s(base_recs: list[dict], cand_recs: list[dict], label: str) -> dict:
    """完了条件の項目7: 基準が240秒以内に確定した問題をすべて同じ結論で確定し、全問で詰みと不詰の入れ替わりが0件。"""
    b_map = {r["id"]: r for r in base_recs}
    c_map = {r["id"]: r for r in cand_recs}
    lost_within_240s: list[str] = []
    flipped_any: list[str] = []
    excluded_near_limit: list[str] = []
    base_within_240s = 0
    base_decided_all = 0
    cand_decided_all = 0

    for pid, br in b_map.items():
        cr = c_map[pid]
        bv = br["stats"]["verified"]
        cv = cr["stats"]["verified"]
        bt = int(br["stats"]["total_us"])
        if bv in ("mate", "nomate"):
            base_decided_all += 1
            if bt <= THRESHOLD_240S_US:
                base_within_240s += 1
                if cv != bv:
                    lost_within_240s.append(f"{pid} ({bt/1e6:.2f}s): {bv} -> {cv}")
            else:
                excluded_near_limit.append(f"{pid} ({bt/1e6:.2f}s): {bv} -> {cv}")
        if cv in ("mate", "nomate"):
            cand_decided_all += 1
        if bv in ("mate", "nomate") and cv in ("mate", "nomate") and bv != cv:
            flipped_any.append(f"{pid}: {bv} -> {cv}")

    return {
        "label": label,
        "base_decided_all": base_decided_all,
        "base_within_240s": base_within_240s,
        "cand_decided_all": cand_decided_all,
        "excluded_near_limit": excluded_near_limit,
        "lost_within_240s": lost_within_240s,
        "flipped_any": flipped_any,
        "passed": len(lost_within_240s) == 0 and len(flipped_any) == 0,
    }


def check_criterion8(base_recs: list[dict], cand_recs: list[dict], label: str, has_cooks: bool) -> dict:
    b_map = {r["id"]: r for r in base_recs}
    c_map = {r["id"]: r for r in cand_recs}
    mate_lost: list[str] = []
    shortest_lost_or_changed: list[str] = []
    main_line_lost: list[str] = []
    cook_mismatch_on_same_line: list[str] = []
    differing_main_lines: list[dict] = []

    base_mate = cand_mate = 0
    base_exact = cand_exact = 0
    base_restored = cand_restored = 0

    for pid, br in b_map.items():
        cr = c_map[pid]
        if br["error"] is not None:
            continue
        bv = br["stats"]["verified"]
        cv = cr["stats"]["verified"]
        if bv == "mate":
            base_mate += 1
            if cv != "mate":
                mate_lost.append(pid)
        if cv == "mate":
            cand_mate += 1

        bsh = br.get("shortest")
        csh = cr.get("shortest")
        if bsh and bsh["status"] == "exact":
            base_exact += 1
            if not csh or csh["status"] != "exact" or csh["plies"] != bsh["plies"]:
                shortest_lost_or_changed.append(f"{pid}: {bsh} -> {csh}")
        if csh and csh["status"] == "exact":
            cand_exact += 1

        if bsh and bsh["line"] == "restored":
            base_restored += 1
            if not csh or csh["line"] != "restored":
                main_line_lost.append(pid)
            else:
                bck = br["cook"]["status"] if has_cooks and br.get("cook") else None
                cck = cr["cook"]["status"] if has_cooks and cr.get("cook") else None
                if br["moves"] == cr["moves"]:
                    if has_cooks and bck in ("found", "none") and cck != bck:
                        cook_mismatch_on_same_line.append(f"{pid}: {bck} -> {cck}")
                else:
                    fd = next(
                        i
                        for i, (m1, m2) in enumerate(zip(br["moves"], cr["moves"]))
                        if m1 != m2
                    )
                    differing_main_lines.append(
                        {
                            "id": pid,
                            "shortest_plies": bsh["plies"],
                            "first_diff_ply_0based": fd,
                            "base_move": br["moves"][fd],
                            "cand_move": cr["moves"][fd],
                            "base_cook_status": bck,
                            "cand_cook_status": cck,
                        }
                    )
        if csh and csh["line"] == "restored":
            cand_restored += 1

    passed = (
        len(mate_lost) == 0
        and len(shortest_lost_or_changed) == 0
        and len(main_line_lost) == 0
        and len(cook_mismatch_on_same_line) == 0
    )
    return {
        "label": label,
        "base_mate": base_mate,
        "cand_mate": cand_mate,
        "base_exact": base_exact,
        "cand_exact": cand_exact,
        "base_restored": base_restored,
        "cand_restored": cand_restored,
        "mate_lost": mate_lost,
        "shortest_lost_or_changed": shortest_lost_or_changed,
        "main_line_lost": main_line_lost,
        "cook_mismatch_on_same_line": cook_mismatch_on_same_line,
        "differing_main_lines": differing_main_lines,
        "passed": passed,
    }


def check_criterion9_cond_t(base_recs: list[dict], cand_recs: list[dict]) -> dict:
    """完了条件の項目9: 条件Tで基準が240秒以内（`mate-stage name=main_line` の経過時間）に本手順を復元した問題をすべて同じ最短手数で復元。"""
    b_map = {r["id"]: r for r in base_recs}
    c_map = {r["id"]: r for r in cand_recs}
    lost_or_changed: list[str] = []
    excluded_over_240s: list[str] = []
    base_within_240s = 0
    base_restored_all = 0
    cand_restored_all = 0

    for pid, br in b_map.items():
        cr = c_map[pid]
        bsh = br.get("shortest")
        csh = cr.get("shortest")
        if csh and csh["line"] == "restored":
            cand_restored_all += 1
        if bsh and bsh["line"] == "restored":
            base_restored_all += 1
            ml_stage = br.get("stage_first", {}).get("main_line")
            if ml_stage is None:
                raise RuntimeError(f"Cond T {pid}: restored without main_line stage")
            ml_us = int(ml_stage["time_us"])
            if ml_us <= THRESHOLD_240S_US:
                base_within_240s += 1
                if (
                    not csh
                    or csh["line"] != "restored"
                    or csh["status"] != "exact"
                    or csh["plies"] != bsh["plies"]
                ):
                    lost_or_changed.append(
                        f"{pid} ({ml_us/1e6:.2f}s): base={bsh} -> cand={csh}"
                    )
            else:
                excluded_over_240s.append(f"{pid} ({ml_us/1e6:.2f}s)")

    return {
        "base_restored_all": base_restored_all,
        "base_within_240s": base_within_240s,
        "cand_restored_all": cand_restored_all,
        "excluded_over_240s": excluded_over_240s,
        "lost_or_changed": lost_or_changed,
        "passed": len(lost_or_changed) == 0,
    }


def collect_contradictions_and_replay_check(records: list[dict], label: str) -> int:
    c_total = 0
    for r in records:
        if r["error"] is not None:
            continue
        c_total += int(r["stats"]["contradictions"])
        if r["stats"]["verified"] == "mate" and not r["replay_verified"]:
            raise RuntimeError(f"{label} {r['id']}: mate not replay_verified")
        ck = r.get("cook")
        if ck and ck["status"] == "found" and not r["cook_replay_verified"]:
            raise RuntimeError(f"{label} {r['id']}: cook not replay_verified")
    return c_total


def cmd_verify(args: argparse.Namespace) -> int:
    load = lambda p: json.loads(p.read_text(encoding="utf-8"))

    cand_v = load(args.cand_v)
    base_a = load(args.base_a)["records"]
    cand_a = load(args.cand_a)["records"]
    base_c = load(args.base_c)["by_hash"]
    cand_c = load(args.cand_c)["by_hash"]
    base_c2 = load(args.base_c2)["records"]
    cand_c2 = load(args.cand_c2)["records"]
    base_m = load(args.base_m)["records"]
    cand_m = load(args.cand_m)["records"]

    contradictions = 0
    for lbl, recs in [
        ("cand_v", cand_v["records"]),
        ("cand_a", cand_a),
        ("cand_c_256", cand_c["256"]),
        ("cand_c_16", cand_c["16"]),
        ("cand_c2", cand_c2),
        ("cand_m", cand_m),
    ]:
        contradictions += collect_contradictions_and_replay_check(recs, lbl)

    # 項目4: 条件V 256, 64, 16 MiB
    crit4 = {
        hm: cand_v["by_hash"][hm]["stats"]["verified"] for hm in ("256", "64", "16")
    }
    crit4_passed = all(v == "mate" for v in crit4.values())

    # 項目6: 条件A, C(256, 16), C2
    crit6 = {
        "cond_a": check_retention(base_a, cand_a, "Cond A"),
        "cond_c_256": check_retention(base_c["256"], cand_c["256"], "Cond C 256 MiB"),
        "cond_c_16": check_retention(base_c["16"], cand_c["16"], "Cond C 16 MiB"),
        "cond_c2": check_retention(base_c2, cand_c2, "Cond C2"),
    }
    crit6_passed = all(v["passed"] for v in crit6.values())

    # 項目8 (C2, M, および final なら L も)
    crit8: dict[str, dict] = {
        "cond_c2": check_criterion8(base_c2, cand_c2, "Cond C2", has_cooks=False),
        "cond_m": check_criterion8(base_m, cand_m, "Cond M", has_cooks=True),
    }

    report: dict = {"mode": args.mode}

    if args.mode == "final":
        cand_s = load(args.cand_s)["records"]
        cand_n = load(args.cand_n)["records"]
        base_b = load(args.base_b)["records"]
        cand_b = load(args.cand_b)["records"]
        base_d = load(args.base_d)["records"]
        cand_d = load(args.cand_d)["records"]
        base_l = load(args.base_l)["records"]
        cand_l = load(args.cand_l)["records"]
        base_t = load(args.base_t)["records"]
        cand_t = load(args.cand_t)["records"]

        for lbl, recs in [
            ("cand_s", cand_s),
            ("cand_n", cand_n),
            ("cand_b", cand_b),
            ("cand_d", cand_d),
            ("cand_l", cand_l),
            ("cand_t", cand_t),
            ("base_b", base_b),
            ("base_d", base_d),
            ("base_l", base_l),
            ("base_m", base_m),
            ("base_t", base_t),
        ]:
            contradictions += collect_contradictions_and_replay_check(recs, lbl)

        # 項目3: 条件S 最初の連続3試行すべて詰み
        s_trials = [
            {
                "id": r["id"],
                "verified": r["stats"]["verified"],
                "total_us": r["stats"]["total_us"],
                "visits": r["stats"]["visits"],
            }
            for r in cand_s[:3]
        ]
        crit3_passed = len(s_trials) == 3 and all(t["verified"] == "mate" for t in s_trials)

        # 項目5: 条件N フェーズ0試作2の5作品すべて同じ結論
        n_map = {r["id"]: r["stats"]["verified"] for r in cand_n}
        n_lost = [
            f"{pid}: expected {exp}, got {n_map.get(pid)}"
            for pid, exp in PHASE0_PROTO2_COND_N_BASELINE.items()
            if n_map.get(pid) != exp
        ]
        crit5 = {"results": n_map, "lost": n_lost, "passed": len(n_lost) == 0}

        # 項目7: 条件B と 条件D
        crit7 = {
            "cond_b": check_timed_retention_240s(base_b, cand_b, "Cond B"),
            "cond_d": check_timed_retention_240s(base_d, cand_d, "Cond D"),
        }
        crit7_passed = all(v["passed"] for v in crit7.values())

        # 項目8 に 条件L を追加
        crit8["cond_l"] = check_criterion8(base_l, cand_l, "Cond L", has_cooks=True)

        # 項目9: 条件T
        crit9 = check_criterion9_cond_t(base_t, cand_t)

        crit8_passed = all(v["passed"] for v in crit8.values())
        crit2_passed = contradictions == 0
        all_passed = (
            crit2_passed
            and crit3_passed
            and crit4_passed
            and crit5["passed"]
            and crit6_passed
            and crit7_passed
            and crit8_passed
            and crit9["passed"]
        )
        report.update(
            {
                "all_passed": all_passed,
                "criterion_2_contradictions": contradictions,
                "criterion_2_passed": crit2_passed,
                "criterion_3_cond_s": {"trials": s_trials, "passed": crit3_passed},
                "criterion_4_cond_v": {"by_hash": crit4, "passed": crit4_passed},
                "criterion_5_cond_n": crit5,
                "criterion_6_retention": {"details": crit6, "passed": crit6_passed},
                "criterion_7_timed_240s": {"details": crit7, "passed": crit7_passed},
                "criterion_8_shortest_and_cooks": {"details": crit8, "passed": crit8_passed},
                "criterion_9_cond_t": crit9,
            }
        )
    else:
        crit8_passed = all(v["passed"] for v in crit8.values())
        crit2_passed = contradictions == 0
        all_passed = crit2_passed and crit4_passed and crit6_passed and crit8_passed
        report.update(
            {
                "all_passed": all_passed,
                "criterion_2_contradictions": contradictions,
                "criterion_2_passed": crit2_passed,
                "criterion_4_cond_v": {"by_hash": crit4, "passed": crit4_passed},
                "criterion_6_retention": {"details": crit6, "passed": crit6_passed},
                "criterion_8_c2_m": {"details": crit8, "passed": crit8_passed},
            }
        )

    args.out_json.parent.mkdir(parents=True, exist_ok=True)
    args.out_json.write_text(json.dumps(report, indent=2, ensure_ascii=False), encoding="utf-8")
    print(f"Verification ({args.mode}): all_passed={report['all_passed']}")
    return 0 if report["all_passed"] else 1


def main() -> int:
    parser = argparse.ArgumentParser()
    sub = parser.add_subparsers(dest="cmd", required=True)

    p_run = sub.add_parser("run")
    p_run.add_argument(
        "--cond",
        choices=[
            "cond-s",
            "cond-v",
            "cond-n",
            "cond-a",
            "cond-b",
            "cond-c",
            "cond-d",
            "cond-c2",
            "cond-l",
            "cond-m",
            "cond-t",
        ],
        required=True,
    )
    p_run.add_argument("--engine", type=Path, required=True)
    p_run.add_argument("--referee-engine", type=Path)
    p_run.add_argument("--eval-file", type=Path, required=True)
    p_run.add_argument("--cores", type=str, default="0")
    p_run.add_argument("--trials", type=int, default=3)
    p_run.add_argument("--matenro-json", type=Path)
    p_run.add_argument("--long-problems", type=Path)
    p_run.add_argument("--positions", type=Path)
    p_run.add_argument("--problems", type=Path)
    p_run.add_argument("--corpus", type=Path)
    p_run.add_argument("--out-csv", type=Path, required=True)
    p_run.add_argument("--out-json", type=Path, required=True)
    p_run.set_defaults(func=cmd_run)

    p_ver = sub.add_parser("verify")
    p_ver.add_argument("--mode", choices=["phase4", "final"], required=True)
    p_ver.add_argument("--cand-s", type=Path)
    p_ver.add_argument("--cand-v", type=Path, required=True)
    p_ver.add_argument("--cand-n", type=Path)
    p_ver.add_argument("--base-a", type=Path, required=True)
    p_ver.add_argument("--cand-a", type=Path, required=True)
    p_ver.add_argument("--base-b", type=Path)
    p_ver.add_argument("--cand-b", type=Path)
    p_ver.add_argument("--base-c", type=Path, required=True)
    p_ver.add_argument("--cand-c", type=Path, required=True)
    p_ver.add_argument("--base-d", type=Path)
    p_ver.add_argument("--cand-d", type=Path)
    p_ver.add_argument("--base-c2", type=Path, required=True)
    p_ver.add_argument("--cand-c2", type=Path, required=True)
    p_ver.add_argument("--base-l", type=Path)
    p_ver.add_argument("--cand-l", type=Path)
    p_ver.add_argument("--base-m", type=Path, required=True)
    p_ver.add_argument("--cand-m", type=Path, required=True)
    p_ver.add_argument("--base-t", type=Path)
    p_ver.add_argument("--cand-t", type=Path)
    p_ver.add_argument("--out-json", type=Path, required=True)
    p_ver.set_defaults(func=cmd_verify)

    args = parser.parse_args()
    return args.func(args)


if __name__ == "__main__":
    raise SystemExit(main())
