#!/usr/bin/env python3
"""段階検証（フェーズ1・2）および最終測定・完了条件検証スクリプト（mate-search-any-upper-bound-line）。

設計書 `docs/plans/mate-search-any-upper-bound-line.md` の「検証 > 測定」節と「完了条件」節（項目2〜8）に従い、
各条件（S, V, N, A, B, C, D, C2, L, M, T）を実行し、返された詰み手順および余詰手順をすべて
別プロセスの審判（USIの `usinewgame`・`position`・`moves`・`state`）で再生検証および末尾の王手回避検証を行って、
SFENを含まないCSVとJSONを書き出す。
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
COND_N_EXPECTED_MATES: tuple[str, ...] = (
    "tumechu10",
    "tumechu20",
    "tumechu30",
    "tumechu70",
    "tumechu90",
)
THRESHOLD_240S_US = 240_000_000
THRESHOLD_60S_US = 60_000_000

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
STAT_12_DET_KEYS = STAT_16_KEYS[:12]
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
    """探索とは別のプロセスでUSIの `usinewgame`・`position`・`moves`・`state` により手順再生と末尾の王手回避を検証する審判。"""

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

    def _set_pos(self, pos_base: str, moves: list[str]) -> None:
        self.send("usinewgame")
        if moves:
            self.send(f"{pos_base} moves {' '.join(moves)}")
        else:
            self.send(pos_base)

    def verify_line(
        self,
        rules: str,
        sfen: str | None,
        base_moves: list[str],
        line_moves: list[str],
        expected_plies: int | None,
        label: str,
    ) -> tuple[str, bool]:
        if not line_moves:
            raise RuntimeError(f"{label}: empty mate line")
        if expected_plies is not None and len(line_moves) != expected_plies:
            raise RuntimeError(
                f"{label}: expected {expected_plies} moves, got {len(line_moves)}"
            )
        plies = len(line_moves)
        pos_base = f"position sfen {sfen}" if sfen else "position startpos"
        self.send(f"setoption name RuleSet value {rules}")

        self._set_pos(pos_base, base_moves)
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
            self._set_pos(pos_base, base_moves + line_moves[:-1])
            self.send("state")
            st_before = self.read_until("state", f"{label} before end")
            if not st_before.endswith(" status ongoing"):
                raise RuntimeError(
                    f"{label}: ended early before ply {plies}: {st_before}"
                )

        self._set_pos(pos_base, base_moves + line_moves)
        self.send("state")
        st_end = self.read_until("state", f"{label} at end")
        win_marker = f" status win {attacker_color} "
        if win_marker not in st_end:
            raise RuntimeError(
                f"{label}: expected win for {attacker_color} at ply {plies}, got {st_end}"
            )
        final_win_reason = st_end.split(win_marker, 1)[1].strip()

        trailing_escape_violation = False
        if plies >= 2 and final_win_reason == "royal-capture":
            def_prefix = base_moves + line_moves[:-2]
            self._set_pos(pos_base, def_prefix)
            self.send("moves")
            def_moves_line = self.read_until("moves", f"{label} defender moves")
            def_legal = def_moves_line.split()[1:]
            rc_suffix = f" status win {attacker_color} royal-capture"
            for reply in def_legal:
                self._set_pos(pos_base, def_prefix + [reply])
                self.send("state")
                st_reply = self.read_until("state", f"{label} after reply {reply}")
                if not st_reply.endswith(" status ongoing"):
                    continue
                self.send("moves")
                att_moves_line = self.read_until("moves", f"{label} attacker moves")
                att_legal = att_moves_line.split()[1:]
                allows_rc = False
                for att_mv in att_legal:
                    self._set_pos(pos_base, def_prefix + [reply, att_mv])
                    self.send("state")
                    st_att = self.read_until("state", f"{label} after {reply} {att_mv}")
                    if st_att.endswith(rc_suffix):
                        allows_rc = True
                        break
                if not allows_rc:
                    trailing_escape_violation = True
                    break

        return final_win_reason, trailing_escape_violation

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
            "stage_first": {},
            "upper_updates": 0,
            "shortest": None,
            "cook": None,
            "moves": [],
            "cook_moves": [],
            "replay_verified": False,
            "final_win_reason": "",
            "trailing_escape_violation": False,
            "cook_replay_verified": False,
            "cook_final_win_reason": "",
            "cook_trailing_escape_violation": False,
            "wall_us": wall_us,
        }

    if int(stats["contradictions"]) != 0 or stats["reason"] == "contradiction":
        raise RuntimeError(f"{pid}: contradiction in {stats_lines[0]}")

    if goal == "any" and (stages or shortest_lines or cook_lines):
        raise RuntimeError(
            f"{pid}: unexpected stage/shortest/cook lines in any mode"
        )

    shortest = parse_mate_shortest(shortest_lines[0]) if shortest_lines else None
    cook = parse_mate_cook(cook_lines[0]) if cook_lines else None
    if shortest and shortest.get("reason") == "contradiction":
        raise RuntimeError(f"{pid}: shortest contradiction")
    if cook and cook.get("reason") == "contradiction":
        raise RuntimeError(f"{pid}: cook contradiction")

    replay_verified = False
    final_win_reason = ""
    trailing_escape_violation = False
    cook_replay_verified = False
    cook_final_win_reason = ""
    cook_trailing_escape_violation = False
    cook_moves: list[str] = []

    if stats["verified"] == "mate":
        expected_plies = int(shortest["plies"]) if shortest is not None else None
        final_win_reason, trailing_escape_violation = referee.verify_line(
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
            cook_final_win_reason, cook_trailing_escape_violation = referee.verify_line(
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
        "final_win_reason": final_win_reason,
        "trailing_escape_violation": trailing_escape_violation,
        "cook_replay_verified": cook_replay_verified,
        "cook_final_win_reason": cook_final_win_reason,
        "cook_trailing_escape_violation": cook_trailing_escape_violation,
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
        "final_win_reason",
        "trailing_escape_violation",
    ]
    if goal in ("shortest", "shortest_and_cooks"):
        fields.extend(
            [
                "shortest_status",
                "shortest_plies",
                "line_status",
                "shortest_reason",
                "exists_plies",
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
                "cook_final_win_reason",
                "cook_trailing_escape_violation",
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
                "final_win_reason": r["final_win_reason"],
                "trailing_escape_violation": (
                    "true" if r["trailing_escape_violation"] else "false"
                ),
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
                row["exists_plies"] = sf.get("exists", {}).get("plies", "")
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
                row["cook_final_win_reason"] = r["cook_final_win_reason"]
                row["cook_trailing_escape_violation"] = (
                    "true" if r["cook_trailing_escape_violation"] else "false"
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
        "trailing_escape_violations": sum(
            1 for r in valid if r["trailing_escape_violation"]
        ),
        "cook_trailing_escape_violations": sum(
            1 for r in valid if r["cook_trailing_escape_violation"]
        ),
        "visits_total": sum(int(r["stats"]["visits"]) for r in valid),
        "nodes_total": sum(int(r["stats"]["nodes"]) for r in valid),
        "research_nodes_total": sum(int(r["stats"]["research_nodes"]) for r in valid),
        "verifier_positions_total": sum(
            int(r["stats"]["verifier_positions"]) for r in valid
        ),
        "store_failures_total": sum(int(r["stats"]["store_failures"]) for r in valid),
        "researches_total": sum(int(r["stats"]["researches"]) for r in valid),
        "contradictions_total": sum(int(r["stats"]["contradictions"]) for r in valid),
        "reuses_total": sum(int(r["stats"]["reuses"]) for r in valid),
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
    goal_ov = args.goal_override
    t0 = time.monotonic()

    if cond == "cond-s":
        matenro = json.loads(args.matenro_json.read_text(encoding="utf-8"))
        items = [
            {"id": f"trial_{i}", "rules": "JCSA", "sfen": matenro["sfen"], "moves": []}
            for i in range(1, args.trials + 1)
        ]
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
        payload = {
            "cond": cond,
            "wall_s": time.monotonic() - t0,
            "summary": summarize_records(records),
            "records": records,
        }

    elif cond == "cond-v":
        eff_goal = goal_ov or "any"
        matenro = json.loads(args.matenro_json.read_text(encoding="utf-8"))
        hash_list = (
            [int(x) for x in args.hash_list.split(",")]
            if args.hash_list
            else [256, 64, 16]
        )
        all_recs: list[dict] = []
        by_hash: dict[str, dict] = {}
        for hm in hash_list:
            recs = execute_batch(
                [
                    {
                        "id": f"matenro_{hm}mib",
                        "rules": "JCSA",
                        "sfen": matenro["sfen"],
                        "moves": [],
                    }
                ],
                args.engine,
                ref_bin,
                args.eval_file,
                [cores[0]],
                hash_mib=hm,
                effective_hash_mib=hm,
                goal=eff_goal,
                effective_goal=eff_goal,
                go_cmd="go mate infinite nodes 10000000",
                fresh_per_item=True,
            )
            all_recs.extend(recs)
            by_hash[str(hm)] = recs[0]
        write_sfen_free_csv(args.out_csv, all_recs, eff_goal)
        payload = {
            "cond": cond,
            "goal": eff_goal,
            "wall_s": time.monotonic() - t0,
            "summary": summarize_records(all_recs),
            "by_hash": by_hash,
            "records": all_recs,
        }

    elif cond == "cond-n":
        eff_goal = goal_ov or "any"
        rows = list(
            csv.DictReader(
                args.long_problems.open("r", encoding="utf-8", newline="")
            )
        )
        items = [
            {"id": r["id"], "rules": "JCSA", "sfen": r["sfen"], "moves": []}
            for r in rows
        ]
        records = execute_batch(
            items,
            args.engine,
            ref_bin,
            args.eval_file,
            cores,
            256,
            256,
            eff_goal,
            eff_goal,
            "go mate infinite nodes 20000000",
            fresh_per_item=False,
        )
        write_sfen_free_csv(args.out_csv, records, eff_goal)
        payload = {
            "cond": cond,
            "goal": eff_goal,
            "wall_s": time.monotonic() - t0,
            "summary": summarize_records(records),
            "records": records,
        }

    elif cond == "cond-a":
        eff_goal = goal_ov or "any"
        rows = list(
            csv.DictReader(args.positions.open("r", encoding="utf-8", newline=""))
        )
        items = [
            {"id": r["id"], "rules": "JCSA", "sfen": r["sfen"], "moves": []}
            for r in rows
        ]
        records = execute_batch(
            items,
            args.engine,
            ref_bin,
            args.eval_file,
            cores,
            256,
            256,
            eff_goal,
            eff_goal,
            "go mate infinite nodes 2000000",
            fresh_per_item=False,
        )
        write_sfen_free_csv(args.out_csv, records, eff_goal)
        payload = {
            "cond": cond,
            "goal": eff_goal,
            "wall_s": time.monotonic() - t0,
            "summary": summarize_records(records),
            "records": records,
        }

    elif cond in ("cond-b", "cond-d"):
        hm = 1024 if cond == "cond-b" else 16
        rows = list(
            csv.DictReader(args.problems.open("r", encoding="utf-8", newline=""))
        )
        items = [
            {"id": r["id"], "rules": "JCSA", "sfen": r["sfen"], "moves": []}
            for r in rows
        ]
        records = execute_batch(
            items,
            args.engine,
            ref_bin,
            args.eval_file,
            cores,
            hm,
            hm,
            "any",
            "any",
            "go mate 300000",
            fresh_per_item=True,
        )
        write_sfen_free_csv(args.out_csv, records, "any")
        payload = {
            "cond": cond,
            "wall_s": time.monotonic() - t0,
            "summary": summarize_records(records),
            "records": records,
        }

    elif cond == "cond-c":
        eff_goal = goal_ov or "any"
        items = load_corpus_items(args.corpus)
        hash_list = (
            [int(x) for x in args.hash_list.split(",")]
            if args.hash_list
            else [256, 16]
        )
        by_hash_c: dict[str, list[dict]] = {}
        for hm in hash_list:
            recs = execute_batch(
                items,
                args.engine,
                ref_bin,
                args.eval_file,
                cores,
                hm,
                hm,
                eff_goal,
                eff_goal,
                "go mate infinite nodes 200000",
                fresh_per_item=False,
            )
            by_hash_c[str(hm)] = recs
            csv_p = args.out_csv.parent / f"{args.out_csv.stem}-{hm}mib.csv"
            write_sfen_free_csv(csv_p, recs, eff_goal)
        payload = {
            "cond": cond,
            "goal": eff_goal,
            "wall_s": time.monotonic() - t0,
            "summaries": {k: summarize_records(v) for k, v in by_hash_c.items()},
            "by_hash": by_hash_c,
        }

    elif cond == "cond-c2":
        items = load_corpus_items(args.corpus)
        records = execute_batch(
            items,
            args.engine,
            ref_bin,
            args.eval_file,
            cores,
            256,
            256,
            "shortest",
            "shortest",
            "go mate infinite nodes 200000",
            fresh_per_item=False,
        )
        write_sfen_free_csv(args.out_csv, records, "shortest")
        payload = {
            "cond": cond,
            "wall_s": time.monotonic() - t0,
            "summary": summarize_records(records),
            "records": records,
        }

    elif cond == "cond-l":
        rows = list(
            csv.DictReader(args.problems.open("r", encoding="utf-8", newline=""))
        )
        by_id = {r["id"]: r for r in rows}
        items = [
            {"id": pid, "rules": "JCSA", "sfen": by_id[pid]["sfen"], "moves": []}
            for pid in LONG_5
        ]
        records = execute_batch(
            items,
            args.engine,
            ref_bin,
            args.eval_file,
            cores,
            1024,
            1024,
            "shortest_and_cooks",
            "shortest_and_cooks",
            "go mate infinite nodes 300000000",
            fresh_per_item=True,
        )
        write_sfen_free_csv(args.out_csv, records, "shortest_and_cooks")
        payload = {
            "cond": cond,
            "wall_s": time.monotonic() - t0,
            "summary": summarize_records(records),
            "records": records,
        }

    elif cond in ("cond-m", "cond-t"):
        rows = [
            r
            for r in csv.DictReader(
                args.problems.open("r", encoding="utf-8", newline="")
            )
            if r["noted_unsolvable"] == "False" and r["id"] != "kh01"
        ]
        assert len(rows) == 121
        items = [
            {"id": r["id"], "rules": "JCSA", "sfen": r["sfen"], "moves": []}
            for r in rows
        ]
        go_cmd = (
            "go mate infinite nodes 60000000" if cond == "cond-m" else "go mate 300000"
        )
        records = execute_batch(
            items,
            args.engine,
            ref_bin,
            args.eval_file,
            cores,
            1024,
            1024,
            "shortest_and_cooks",
            "shortest_and_cooks",
            go_cmd,
            fresh_per_item=True,
        )
        write_sfen_free_csv(args.out_csv, records, "shortest_and_cooks")
        payload = {
            "cond": cond,
            "wall_s": time.monotonic() - t0,
            "summary": summarize_records(records),
            "records": records,
        }
    else:
        raise ValueError(cond)

    args.out_json.parent.mkdir(parents=True, exist_ok=True)
    args.out_json.write_text(
        json.dumps(payload, indent=2, ensure_ascii=False), encoding="utf-8"
    )
    print(f"Finished {cond} (goal={payload.get('goal', cond)}) in {payload['wall_s']:.2f}s")
    return 0


def check_basic_health(
    records: list[dict], label: str, require_trailing_escape: bool
) -> dict:
    contradictions = 0
    trailing_violations: list[str] = []
    cook_trailing_violations: list[str] = []
    for r in records:
        if r["error"] is not None:
            continue
        contradictions += int(r["stats"]["contradictions"])
        if r["stats"]["verified"] == "mate":
            if not r["replay_verified"]:
                raise RuntimeError(f"{label} {r['id']}: mate not replay_verified")
            if r["trailing_escape_violation"]:
                trailing_violations.append(r["id"])
        ck = r.get("cook")
        if ck and ck["status"] == "found":
            if not r["cook_replay_verified"]:
                raise RuntimeError(f"{label} {r['id']}: cook not replay_verified")
            if r["cook_trailing_escape_violation"]:
                cook_trailing_violations.append(r["id"])
    passed = contradictions == 0 and (
        not require_trailing_escape
        or (len(trailing_violations) == 0 and len(cook_trailing_violations) == 0)
    )
    return {
        "label": label,
        "contradictions": contradictions,
        "trailing_violations": trailing_violations,
        "cook_trailing_violations": cook_trailing_violations,
        "passed": passed,
    }


def check_any_vs_shortest_exists(
    base_any_recs: list[dict] | None,
    base_shortest_recs: list[dict],
    cand_any_recs: list[dict],
    label: str,
) -> dict:
    b_any_map = {r["id"]: r for r in base_any_recs} if base_any_recs else None
    b_sh_map = {r["id"]: r for r in base_shortest_recs}
    c_map = {r["id"]: r for r in cand_any_recs}
    mismatches: list[str] = []
    lost_vs_base_any: list[str] = []
    matched = 0

    for pid, bsh in b_sh_map.items():
        cr = c_map[pid]
        if bsh["error"] is not None or cr["error"] is not None:
            if bsh["error"] != cr["error"]:
                mismatches.append(
                    f"{pid}: error mismatch {bsh['error']} vs {cr['error']}"
                )
            else:
                matched += 1
            continue

        if b_any_map is not None:
            ba = b_any_map[pid]
            bav = ba["stats"]["verified"]
            if bav in ("mate", "nomate") and cr["stats"]["verified"] != bav:
                lost_vs_base_any.append(
                    f"{pid}: base_any={bav} -> cand_any={cr['stats']['verified']}"
                )

        b_ver = bsh["stats"]["verified"]
        c_ver = cr["stats"]["verified"]
        if b_ver != c_ver:
            mismatches.append(f"{pid}: verified {b_ver} vs {c_ver}")
            continue

        if b_ver == "mate":
            ex = bsh["stage_first"].get("exists")
            if ex is None:
                mismatches.append(f"{pid}: base_shortest mate missing exists stage")
                continue
            exp_visits = int(ex["visits"])
            exp_plies = int(ex["plies"])
            got_visits = int(cr["stats"]["visits"])
            got_plies = len(cr["moves"])
            if got_visits != exp_visits or got_plies != exp_plies:
                mismatches.append(
                    f"{pid}: expected (visits={exp_visits}, plies={exp_plies}), got (visits={got_visits}, plies={got_plies})"
                )
            else:
                matched += 1
        else:
            exp_visits = int(bsh["stats"]["visits"])
            got_visits = int(cr["stats"]["visits"])
            if got_visits != exp_visits or len(cr["moves"]) != 0:
                mismatches.append(
                    f"{pid} ({b_ver}): expected visits={exp_visits}, got {got_visits}"
                )
            else:
                matched += 1

    return {
        "label": label,
        "total": len(b_sh_map),
        "matched": matched,
        "lost_vs_base_any": lost_vs_base_any,
        "mismatches": mismatches,
        "passed": len(mismatches) == 0 and len(lost_vs_base_any) == 0,
    }


def check_shortest_parity(
    base_recs: list[dict], cand_recs: list[dict], label: str, has_cooks: bool
) -> dict:
    """完了条件7: 統計12項目、mate-shortest全欄、復元済み本手順、mate-cook全判定欄、復元済み余詰手順の完全一致、および上界手順項目の手数・末尾2手以外の接頭辞一致。"""
    b_map = {r["id"]: r for r in base_recs}
    c_map = {r["id"]: r for r in cand_recs}
    mismatches: list[str] = []
    upper_bound_tail_changed: list[str] = []
    cook_upper_bound_tail_changed: list[str] = []

    for pid, br in b_map.items():
        cr = c_map[pid]
        if br["error"] != cr["error"]:
            mismatches.append(f"{pid}: error {br['error']} vs {cr['error']}")
            continue
        if br["error"] is not None:
            continue

        for k in STAT_12_DET_KEYS:
            if br["stats"][k] != cr["stats"][k]:
                mismatches.append(
                    f"{pid}: stats.{k} {br['stats'][k]} != {cr['stats'][k]}"
                )

        bsh = br.get("shortest")
        csh = cr.get("shortest")
        if bsh != csh:
            mismatches.append(f"{pid}: mate-shortest {bsh} != {csh}")
            continue

        if bsh is not None:
            if bsh["line"] == "restored":
                if br["moves"] != cr["moves"]:
                    mismatches.append(f"{pid}: restored main line mismatch")
            else:
                if len(br["moves"]) != len(cr["moves"]):
                    mismatches.append(
                        f"{pid}: upper-bound len {len(br['moves'])} != {len(cr['moves'])}"
                    )
                elif len(br["moves"]) >= 2 and br["moves"][:-2] != cr["moves"][:-2]:
                    mismatches.append(f"{pid}: upper-bound prefix mismatch")
                elif br["moves"] != cr["moves"]:
                    upper_bound_tail_changed.append(pid)

        if has_cooks:
            bck = br.get("cook")
            cck = cr.get("cook")
            bck_meta = (
                {k: v for k, v in bck.items() if k != "moves"} if bck else None
            )
            cck_meta = (
                {k: v for k, v in cck.items() if k != "moves"} if cck else None
            )
            if bck_meta != cck_meta:
                mismatches.append(f"{pid}: mate-cook meta {bck_meta} != {cck_meta}")
            elif bck and bck["status"] == "found":
                if bck.get("line") == "restored":
                    if br["cook_moves"] != cr["cook_moves"]:
                        mismatches.append(f"{pid}: restored cook line mismatch")
                else:
                    if len(br["cook_moves"]) != len(cr["cook_moves"]):
                        mismatches.append(f"{pid}: upper-bound cook len mismatch")
                    elif (
                        len(br["cook_moves"]) >= 2
                        and br["cook_moves"][:-2] != cr["cook_moves"][:-2]
                    ):
                        mismatches.append(f"{pid}: upper-bound cook prefix mismatch")
                    elif br["cook_moves"] != cr["cook_moves"]:
                        cook_upper_bound_tail_changed.append(pid)

    return {
        "label": label,
        "total": len(b_map),
        "upper_bound_tail_changed": upper_bound_tail_changed,
        "cook_upper_bound_tail_changed": cook_upper_bound_tail_changed,
        "mismatches": mismatches,
        "passed": len(mismatches) == 0,
    }


def check_timed_any_240s(
    base_recs: list[dict], cand_recs: list[dict], label: str
) -> dict:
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


def check_timed_cond_t_240s(base_recs: list[dict], cand_recs: list[dict]) -> dict:
    """完了条件8（条件T）: 詰み不詰反転0・最短手数不一致0・同一本手順での余詰反転0、および240秒以内の各段階（exists, shortest, main_line, cooks）維持。"""
    b_map = {r["id"]: r for r in base_recs}
    c_map = {r["id"]: r for r in cand_recs}
    flipped_mate: list[str] = []
    shortest_mismatch: list[str] = []
    cook_flipped_on_same_line: list[str] = []
    stage_lost: dict[str, list[str]] = {
        "exists": [],
        "shortest": [],
        "main_line": [],
        "cooks": [],
    }
    stage_within_240s_counts: dict[str, int] = {
        "exists": 0,
        "shortest": 0,
        "main_line": 0,
        "cooks": 0,
    }

    for pid, br in b_map.items():
        cr = c_map[pid]
        bv = br["stats"]["verified"]
        cv = cr["stats"]["verified"]
        if bv in ("mate", "nomate") and cv in ("mate", "nomate") and bv != cv:
            flipped_mate.append(f"{pid}: {bv} -> {cv}")

        bsh = br.get("shortest")
        csh = cr.get("shortest")
        if (
            bsh
            and csh
            and bsh["status"] == "exact"
            and csh["status"] == "exact"
            and bsh["plies"] != csh["plies"]
        ):
            shortest_mismatch.append(f"{pid}: {bsh['plies']} vs {csh['plies']}")

        bck = br.get("cook")
        cck = cr.get("cook")
        if (
            bsh
            and csh
            and bsh["line"] == "restored"
            and csh["line"] == "restored"
            and br["moves"] == cr["moves"]
            and bck
            and cck
            and bck["status"] in ("found", "none")
            and cck["status"] in ("found", "none")
            and bck["status"] != cck["status"]
        ):
            cook_flipped_on_same_line.append(
                f"{pid}: {bck['status']} -> {cck['status']}"
            )

        bsf = br.get("stage_first", {})
        if "exists" in bsf and int(bsf["exists"]["time_us"]) <= THRESHOLD_240S_US:
            stage_within_240s_counts["exists"] += 1
            if cv != "mate":
                stage_lost["exists"].append(pid)

        if "shortest" in bsf and int(bsf["shortest"]["time_us"]) <= THRESHOLD_240S_US:
            stage_within_240s_counts["shortest"] += 1
            if not csh or csh["status"] != "exact" or csh["plies"] != bsh["plies"]:
                stage_lost["shortest"].append(pid)

        if "main_line" in bsf and int(bsf["main_line"]["time_us"]) <= THRESHOLD_240S_US:
            stage_within_240s_counts["main_line"] += 1
            if (
                not csh
                or csh["line"] != "restored"
                or csh["status"] != "exact"
                or csh["plies"] != bsh["plies"]
            ):
                stage_lost["main_line"].append(pid)

        if "cooks" in bsf and int(bsf["cooks"]["time_us"]) <= THRESHOLD_240S_US:
            stage_within_240s_counts["cooks"] += 1
            if not cck or cck["status"] not in ("found", "none"):
                stage_lost["cooks"].append(pid)

    passed = (
        len(flipped_mate) == 0
        and len(shortest_mismatch) == 0
        and len(cook_flipped_on_same_line) == 0
        and all(len(v) == 0 for v in stage_lost.values())
    )
    return {
        "stage_within_240s_counts": stage_within_240s_counts,
        "stage_lost": stage_lost,
        "flipped_mate": flipped_mate,
        "shortest_mismatch": shortest_mismatch,
        "cook_flipped_on_same_line": cook_flipped_on_same_line,
        "passed": passed,
    }


def cmd_verify(args: argparse.Namespace) -> int:
    load = lambda p: json.loads(p.read_text(encoding="utf-8"))
    report: dict = {"mode": args.mode}

    if args.mode == "phase1":
        base_c2 = load(args.base_c2)["records"]
        cand_c2 = load(args.cand_c2)["records"]
        hb = check_basic_health(base_c2, "base_c2", require_trailing_escape=False)
        hc = check_basic_health(cand_c2, "cand_c2", require_trailing_escape=True)
        parity = check_shortest_parity(base_c2, cand_c2, "Cond C2", has_cooks=False)
        all_passed = hb["passed"] and hc["passed"] and parity["passed"]
        report.update(
            {
                "all_passed": all_passed,
                "base_health": hb,
                "cand_health": hc,
                "cond_c2_parity": parity,
            }
        )

    elif args.mode == "phase2":
        base_a = load(args.base_a)["records"]
        base_a_sh = load(args.base_a_shortest)["records"]
        cand_a = load(args.cand_a)["records"]
        base_c = load(args.base_c)["by_hash"]
        base_c2 = load(args.base_c2)["records"]
        base_c_16_sh = load(args.base_c_16_shortest)["by_hash"]["16"]
        cand_c = load(args.cand_c)["by_hash"]
        base_v_sh = load(args.base_v_shortest)["by_hash"]
        cand_v = load(args.cand_v)["by_hash"]

        healths = [
            check_basic_health(cand_a, "cand_a", require_trailing_escape=True),
            check_basic_health(cand_c["256"], "cand_c_256", require_trailing_escape=True),
            check_basic_health(cand_c["16"], "cand_c_16", require_trailing_escape=True),
            check_basic_health([cand_v["256"]], "cand_v_256", require_trailing_escape=True),
        ]
        pa = check_any_vs_shortest_exists(base_a, base_a_sh, cand_a, "Cond A")
        pc256 = check_any_vs_shortest_exists(
            base_c["256"], base_c2, cand_c["256"], "Cond C 256 MiB"
        )
        pc16 = check_any_vs_shortest_exists(
            base_c["16"], base_c_16_sh, cand_c["16"], "Cond C 16 MiB"
        )
        pv256 = check_any_vs_shortest_exists(
            None, [base_v_sh["256"]], [cand_v["256"]], "Cond V 256 MiB"
        )
        v256_rec = cand_v["256"]
        v256_tail_ok = (
            v256_rec["stats"]["verified"] == "mate"
            and len(v256_rec["moves"]) == 3271
            and v256_rec["final_win_reason"] == "mate"
            and v256_rec["moves"][-2:] == ["1b1a", "1d1c"]
            and not v256_rec["trailing_escape_violation"]
        )
        all_passed = (
            all(h["passed"] for h in healths)
            and pa["passed"]
            and pc256["passed"]
            and pc16["passed"]
            and pv256["passed"]
            and v256_tail_ok
        )
        report.update(
            {
                "all_passed": all_passed,
                "healths": healths,
                "cond_a": pa,
                "cond_c_256": pc256,
                "cond_c_16": pc16,
                "cond_v_256": pv256,
                "v256_tail": v256_rec["moves"][-2:],
                "v256_final_win_reason": v256_rec["final_win_reason"],
                "v256_tail_ok": v256_tail_ok,
            }
        )

    else:
        cand_s = load(args.cand_s)["records"]
        base_v_sh = load(args.base_v_shortest)
        cand_v = load(args.cand_v)
        base_n = load(args.base_n)["records"]
        base_n_sh = load(args.base_n_shortest)["records"]
        cand_n = load(args.cand_n)["records"]
        base_a = load(args.base_a)["records"]
        base_a_sh = load(args.base_a_shortest)["records"]
        cand_a = load(args.cand_a)["records"]
        base_b = load(args.base_b)["records"]
        cand_b = load(args.cand_b)["records"]
        base_c = load(args.base_c)["by_hash"]
        base_c_16_sh = load(args.base_c_16_shortest)["by_hash"]["16"]
        cand_c = load(args.cand_c)["by_hash"]
        base_d = load(args.base_d)["records"]
        cand_d = load(args.cand_d)["records"]
        base_c2 = load(args.base_c2)["records"]
        cand_c2 = load(args.cand_c2)["records"]
        base_l = load(args.base_l)["records"]
        cand_l = load(args.cand_l)["records"]
        base_m = load(args.base_m)["records"]
        cand_m = load(args.cand_m)["records"]
        base_t = load(args.base_t)["records"]
        cand_t = load(args.cand_t)["records"]

        base_healths = [
            check_basic_health(base_v_sh["records"], "base_v_sh", False),
            check_basic_health(base_n, "base_n", False),
            check_basic_health(base_n_sh, "base_n_sh", False),
            check_basic_health(base_a, "base_a", False),
            check_basic_health(base_a_sh, "base_a_sh", False),
            check_basic_health(base_b, "base_b", False),
            check_basic_health(base_c["256"], "base_c_256", False),
            check_basic_health(base_c["16"], "base_c_16", False),
            check_basic_health(base_c_16_sh, "base_c_16_sh", False),
            check_basic_health(base_d, "base_d", False),
            check_basic_health(base_c2, "base_c2", False),
            check_basic_health(base_l, "base_l", False),
            check_basic_health(base_m, "base_m", False),
            check_basic_health(base_t, "base_t", False),
        ]
        cand_healths = [
            check_basic_health(cand_s, "cand_s", True),
            check_basic_health(cand_v["records"], "cand_v", True),
            check_basic_health(cand_n, "cand_n", True),
            check_basic_health(cand_a, "cand_a", True),
            check_basic_health(cand_b, "cand_b", True),
            check_basic_health(cand_c["256"], "cand_c_256", True),
            check_basic_health(cand_c["16"], "cand_c_16", True),
            check_basic_health(cand_d, "cand_d", True),
            check_basic_health(cand_c2, "cand_c2", True),
            check_basic_health(cand_l, "cand_l", True),
            check_basic_health(cand_m, "cand_m", True),
            check_basic_health(cand_t, "cand_t", True),
        ]
        crit2_passed = all(h["passed"] for h in base_healths) and all(
            h["passed"] for h in cand_healths
        )

        # 完了条件3: 条件S 連続3試行すべて 60秒以内・3,271手・最終手 mate
        s_trials = [
            {
                "id": r["id"],
                "verified": r["stats"]["verified"],
                "total_us": r["stats"]["total_us"],
                "wall_us": r["wall_us"],
                "visits": r["stats"]["visits"],
                "answer_len": len(r["moves"]),
                "final_win_reason": r["final_win_reason"],
                "tail_2": r["moves"][-2:],
                "trailing_escape_violation": r["trailing_escape_violation"],
            }
            for r in cand_s[:3]
        ]
        crit3_passed = len(s_trials) == 3 and all(
            t["verified"] == "mate"
            and t["wall_us"] <= THRESHOLD_60S_US
            and t["answer_len"] == 3271
            and t["final_win_reason"] == "mate"
            and not t["trailing_escape_violation"]
            for t in s_trials
        )

        # 完了条件4: 条件V 256, 64, 16 MiB
        v_parity = check_any_vs_shortest_exists(
            None, base_v_sh["records"], cand_v["records"], "Cond V"
        )
        v_by_hash = {
            hm: {
                "verified": cand_v["by_hash"][hm]["stats"]["verified"],
                "visits": cand_v["by_hash"][hm]["stats"]["visits"],
                "answer_len": len(cand_v["by_hash"][hm]["moves"]),
                "final_win_reason": cand_v["by_hash"][hm]["final_win_reason"],
                "tail_2": cand_v["by_hash"][hm]["moves"][-2:],
                "trailing_escape_violation": cand_v["by_hash"][hm][
                    "trailing_escape_violation"
                ],
            }
            for hm in ("256", "64", "16")
        }
        crit4_passed = (
            v_parity["passed"]
            and all(
                v["verified"] == "mate"
                and 3257 <= v["answer_len"] <= 8192
                and not v["trailing_escape_violation"]
                for v in v_by_hash.values()
            )
            and v_by_hash["256"]["answer_len"] == 3271
            and v_by_hash["256"]["final_win_reason"] == "mate"
        )

        # 完了条件5: 条件N
        n_parity = check_any_vs_shortest_exists(base_n, base_n_sh, cand_n, "Cond N")
        n_map = {r["id"]: r["stats"]["verified"] for r in cand_n}
        n_missing = [pid for pid in COND_N_EXPECTED_MATES if n_map.get(pid) != "mate"]
        crit5 = {
            "parity": n_parity,
            "missing_expected_mates": n_missing,
            "passed": n_parity["passed"] and len(n_missing) == 0,
        }

        # 完了条件6: 条件A と 条件C (256, 16)
        crit6 = {
            "cond_a": check_any_vs_shortest_exists(base_a, base_a_sh, cand_a, "Cond A"),
            "cond_c_256": check_any_vs_shortest_exists(
                base_c["256"], base_c2, cand_c["256"], "Cond C 256 MiB"
            ),
            "cond_c_16": check_any_vs_shortest_exists(
                base_c["16"], base_c_16_sh, cand_c["16"], "Cond C 16 MiB"
            ),
        }
        crit6_passed = all(v["passed"] for v in crit6.values())

        # 完了条件7: 条件C2, 条件L, 条件M
        crit7 = {
            "cond_c2": check_shortest_parity(
                base_c2, cand_c2, "Cond C2", has_cooks=False
            ),
            "cond_l": check_shortest_parity(base_l, cand_l, "Cond L", has_cooks=True),
            "cond_m": check_shortest_parity(base_m, cand_m, "Cond M", has_cooks=True),
        }
        crit7_passed = all(v["passed"] for v in crit7.values())

        # 完了条件8: 条件B, 条件D, 条件T
        crit8 = {
            "cond_b": check_timed_any_240s(base_b, cand_b, "Cond B"),
            "cond_d": check_timed_any_240s(base_d, cand_d, "Cond D"),
            "cond_t": check_timed_cond_t_240s(base_t, cand_t),
        }
        crit8_passed = all(v["passed"] for v in crit8.values())

        all_passed = (
            crit2_passed
            and crit3_passed
            and crit4_passed
            and crit5["passed"]
            and crit6_passed
            and crit7_passed
            and crit8_passed
        )
        report.update(
            {
                "all_passed": all_passed,
                "criterion_2": {
                    "base_healths": base_healths,
                    "cand_healths": cand_healths,
                    "passed": crit2_passed,
                },
                "criterion_3_cond_s": {"trials": s_trials, "passed": crit3_passed},
                "criterion_4_cond_v": {
                    "by_hash": v_by_hash,
                    "parity": v_parity,
                    "passed": crit4_passed,
                },
                "criterion_5_cond_n": crit5,
                "criterion_6_any_parity": {"details": crit6, "passed": crit6_passed},
                "criterion_7_shortest_parity": {
                    "details": crit7,
                    "passed": crit7_passed,
                },
                "criterion_8_timed_240s": {"details": crit8, "passed": crit8_passed},
            }
        )

    args.out_json.parent.mkdir(parents=True, exist_ok=True)
    args.out_json.write_text(
        json.dumps(report, indent=2, ensure_ascii=False), encoding="utf-8"
    )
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
    p_run.add_argument("--goal-override", choices=["any", "shortest"])
    p_run.add_argument("--hash-list", type=str)
    p_run.add_argument("--matenro-json", type=Path)
    p_run.add_argument("--long-problems", type=Path)
    p_run.add_argument("--positions", type=Path)
    p_run.add_argument("--problems", type=Path)
    p_run.add_argument("--corpus", type=Path)
    p_run.add_argument("--out-csv", type=Path, required=True)
    p_run.add_argument("--out-json", type=Path, required=True)
    p_run.set_defaults(func=cmd_run)

    p_ver = sub.add_parser("verify")
    p_ver.add_argument(
        "--mode", choices=["phase1", "phase2", "final"], required=True
    )
    p_ver.add_argument("--cand-s", type=Path)
    p_ver.add_argument("--base-v-shortest", type=Path)
    p_ver.add_argument("--cand-v", type=Path)
    p_ver.add_argument("--base-n", type=Path)
    p_ver.add_argument("--base-n-shortest", type=Path)
    p_ver.add_argument("--cand-n", type=Path)
    p_ver.add_argument("--base-a", type=Path)
    p_ver.add_argument("--base-a-shortest", type=Path)
    p_ver.add_argument("--cand-a", type=Path)
    p_ver.add_argument("--base-b", type=Path)
    p_ver.add_argument("--cand-b", type=Path)
    p_ver.add_argument("--base-c", type=Path)
    p_ver.add_argument("--base-c-16-shortest", type=Path)
    p_ver.add_argument("--cand-c", type=Path)
    p_ver.add_argument("--base-d", type=Path)
    p_ver.add_argument("--cand-d", type=Path)
    p_ver.add_argument("--base-c2", type=Path)
    p_ver.add_argument("--cand-c2", type=Path)
    p_ver.add_argument("--base-l", type=Path)
    p_ver.add_argument("--cand-l", type=Path)
    p_ver.add_argument("--base-m", type=Path)
    p_ver.add_argument("--cand-m", type=Path)
    p_ver.add_argument("--base-t", type=Path)
    p_ver.add_argument("--cand-t", type=Path)
    p_ver.add_argument("--out-json", type=Path, required=True)
    p_ver.set_defaults(func=cmd_verify)

    args = parser.parse_args()
    return args.func(args)


if __name__ == "__main__":
    raise SystemExit(main())
