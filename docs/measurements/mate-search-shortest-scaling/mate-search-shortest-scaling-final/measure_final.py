#!/usr/bin/env python3
"""設計書 mate-search-shortest-scaling の測定スクリプト（フェーズ0の試作と最終測定で共用する）。

設計書 `docs/plans/mate-search-shortest-scaling.md` の「検証 > 測定」節が定める13条件
（S, V, N, A, B, C, D, C2, L, M, T, NS, MS）を実行し、返された詰み手順と余詰手順をすべて
別プロセスの審判（USIの `usinewgame`・`position`・`moves`・`state`）で再生して、末尾の王手回避も検査する。
SFENを含まないCSVと、手順を含むJSONを書き出す。

試作が標準エラーへ出す計測行（`mss-probe-<名前> key=value ...`）は記録の `probes` に取り込む。
`--rss` を付けた条件Sと条件MSは `/usr/bin/time -v` で最大常駐メモリを記録する。
試作の切り替え用の環境変数（`MSS_LB_DIV`、`MSS_REPEAT`）は、このスクリプトを起動した環境から
エンジンへそのまま引き継がれる。

`compare` は、基準と候補のJSONを比べて、設計書の「適格」の判定に使う件数と、失われた結論を出力する。
"""

from __future__ import annotations

import argparse
import csv
import json
import queue
import re
import subprocess
import tempfile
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


PROBE_RE = re.compile(r"^mss-probe-([a-z0-9]+) (.*)$")
RSS_RE = re.compile(r"Maximum resident set size \(kbytes\): (\d+)")


def parse_probes(text: str) -> dict[str, dict[str, str]]:
    probes: dict[str, dict[str, str]] = {}
    for line in text.splitlines():
        m = PROBE_RE.match(line.strip())
        if not m:
            continue
        name = m.group(1)
        if name in probes:
            raise RuntimeError(f"duplicate probe line {name!r}")
        probes[name] = parse_kv(m.group(2).split(), line)
    return probes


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
    measure_rss: bool,
) -> tuple[list[str], int, str, int | None]:
    err_file = tempfile.NamedTemporaryFile("w+", prefix="mss-stderr-", suffix=".log")
    rss_file = tempfile.NamedTemporaryFile("w+", prefix="mss-rss-", suffix=".log")
    cmd = ["taskset", "-c", str(core)]
    if measure_rss:
        cmd += ["/usr/bin/time", "-v", "-o", rss_file.name]
    cmd += [str(binary), "--protocol", "usi"]
    proc = subprocess.Popen(
        cmd,
        stdin=subprocess.PIPE,
        stdout=subprocess.PIPE,
        stderr=err_file,
        text=True,
        bufsize=1,
    )

    def read_err() -> str:
        err_file.seek(0)
        return err_file.read()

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
                err = read_err()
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
        proc.wait(timeout=60)
        if proc.returncode != 0:
            raise RuntimeError(f"{pid}: engine exited with {proc.returncode}; stderr={read_err()}")
        max_rss_kib = None
        if measure_rss:
            rss_file.seek(0)
            m = RSS_RE.search(rss_file.read())
            if not m:
                raise RuntimeError(f"{pid}: no maximum resident set size in time output")
            max_rss_kib = int(m.group(1))
        return lines, wall_us, read_err(), max_rss_kib
    finally:
        if proc.poll() is None:
            proc.kill()
        err_file.close()
        rss_file.close()


class PersistentUsiSession:
    def __init__(
        self,
        binary: Path,
        eval_file: Path,
        core: str,
        hash_mib: int,
        goal: str,
    ) -> None:
        self.err_file = tempfile.NamedTemporaryFile(
            "w+", prefix="mss-stderr-", suffix=".log"
        )
        self.err_pos = 0
        self.proc = subprocess.Popen(
            ["taskset", "-c", str(core), str(binary), "--protocol", "usi"],
            stdin=subprocess.PIPE,
            stdout=subprocess.PIPE,
            stderr=self.err_file,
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
                raise RuntimeError(f"EOF during {ctx}; stderr={self.read_new_err()}")
            s = line.rstrip("\r\n")
            if s.startswith("info string error:") or s.startswith("error"):
                raise RuntimeError(f"engine error during {ctx}: {s}")
            out.append(s)
            if s == prefix or s.startswith(prefix + " "):
                return out

    def read_new_err(self) -> str:
        self.err_file.seek(self.err_pos)
        text = self.err_file.read()
        self.err_pos = self.err_file.tell()
        return text

    def solve(
        self,
        pid: str,
        rules: str,
        sfen: str | None,
        base_moves: list[str],
        go_cmd: str,
    ) -> tuple[list[str], int, str, None]:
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
        return lines, wall_us, self.read_new_err(), None

    def close(self) -> None:
        if self.proc.poll() is None:
            try:
                self.send("quit")
                self.proc.wait(timeout=60)
            except Exception:
                self.proc.kill()
        self.err_file.close()


def parse_and_verify_output(
    item: dict,
    hash_mib: int,
    goal: str,
    lines: list[str],
    wall_us: int,
    err_text: str,
    max_rss_kib: int | None,
    referee: RefereeProcess,
) -> dict:
    record = parse_and_verify_lines(item, hash_mib, goal, lines, wall_us, referee)
    record["probes"] = parse_probes(err_text)
    record["max_rss_kib"] = max_rss_kib
    return record


def parse_and_verify_lines(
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
    measure_rss: bool = False,
) -> list[dict]:
    if fresh_per_item:
        cores_q: queue.Queue[str] = queue.Queue()
        for c in cores:
            cores_q.put(c)

        def run_one(idx_item: tuple[int, dict]) -> tuple:
            idx, it = idx_item
            c = cores_q.get()
            try:
                out = run_fresh_session(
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
                    measure_rss,
                )
                print(f"  done {it['id']} wall={out[1] / 1e6:.1f}s", flush=True)
                return (idx, *out)
            finally:
                cores_q.put(c)

        raw_out: list[tuple] = []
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

        def run_one_p(idx_item: tuple[int, dict]) -> tuple:
            idx, it = idx_item
            w = wq.get()
            try:
                out = w.solve(
                    it["id"], it["rules"], it["sfen"], it.get("moves", []), go_cmd
                )
                return (idx, *out)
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
        for it, (_, lines, w_us, err_text, rss) in zip(items, raw_out, strict=True):
            rec = parse_and_verify_output(
                it, effective_hash_mib, effective_goal, lines, w_us, err_text, rss, ref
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
        "max_rss_kib",
    ]
    probe_fields = sorted(
        {
            f"probe_{name}_{key}"
            for r in records
            for name, kv in r.get("probes", {}).items()
            for key in kv
        }
    )
    fields.extend(probe_fields)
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
                "max_rss_kib": "" if r.get("max_rss_kib") is None else r["max_rss_kib"],
                "moves": " ".join(r["moves"]),
            }
            for field in probe_fields:
                row[field] = ""
            for name, kv in r.get("probes", {}).items():
                for key, value in kv.items():
                    row[f"probe_{name}_{key}"] = value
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

    if cond == "cond-ms":
        matenro = json.loads(args.matenro_json.read_text(encoding="utf-8"))
        records = execute_batch(
            [{"id": "matenro", "rules": "JCSA", "sfen": matenro["sfen"], "moves": []}],
            args.engine,
            ref_bin,
            args.eval_file,
            [cores[0]],
            hash_mib=4096,
            effective_hash_mib=4096,
            goal="shortest",
            effective_goal="shortest",
            go_cmd=f"go mate {args.ms_seconds * 1000}",
            fresh_per_item=True,
            measure_rss=True,
        )
        write_sfen_free_csv(args.out_csv, records, "shortest")
        payload = {
            "cond": cond,
            "wall_s": time.monotonic() - t0,
            "summary": summarize_records(records),
            "records": records,
        }

    elif cond == "cond-ns":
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
            1024,
            1024,
            "shortest",
            "shortest",
            "go mate infinite nodes 200000000",
            fresh_per_item=True,
            measure_rss=True,
        )
        write_sfen_free_csv(args.out_csv, records, "shortest")
        payload = {
            "cond": cond,
            "wall_s": time.monotonic() - t0,
            "summary": summarize_records(records),
            "records": records,
        }

    elif cond == "cond-s":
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
            measure_rss=True,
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
                measure_rss=True,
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


def flatten_records(payload: dict) -> dict[tuple[str, int], dict]:
    if "records" in payload:
        records = payload["records"]
    else:
        records = [r for recs in payload["by_hash"].values() for r in recs]
    out: dict[tuple[str, int], dict] = {}
    for r in records:
        key = (r["id"], int(r["hash_mib"]))
        if key in out:
            raise RuntimeError(f"duplicate record {key}")
        out[key] = r
    return out


def reached(record: dict) -> dict:
    if record["error"] is not None:
        return {"verified": "error", "exact": None, "restored": False, "cooks": False}
    shortest = record.get("shortest")
    cook = record.get("cook")
    return {
        "verified": record["stats"]["verified"],
        "exact": (
            int(shortest["plies"])
            if shortest is not None and shortest["status"] == "exact"
            else None
        ),
        "restored": shortest is not None and shortest["line"] == "restored",
        "cooks": cook is not None and cook["status"] in ("found", "none"),
        "upper": int(shortest["plies"]) if shortest is not None else None,
    }


def count_reached(records: dict[tuple[str, int], dict]) -> dict:
    states = [reached(r) for r in records.values()]
    return {
        "total": len(states),
        "verified": dict(Counter(s["verified"] for s in states)),
        "exact": sum(1 for s in states if s["exact"] is not None),
        "exact_and_restored": sum(
            1 for s in states if s["exact"] is not None and s["restored"]
        ),
        "cooks_complete": sum(1 for s in states if s["cooks"]),
        "visits_total": sum(
            int(r["stats"]["visits"]) for r in records.values() if r["error"] is None
        ),
        "total_us_sum": sum(
            int(r["stats"]["total_us"]) for r in records.values() if r["error"] is None
        ),
    }


def cmd_compare(args: argparse.Namespace) -> int:
    base = flatten_records(json.loads(args.base.read_text(encoding="utf-8")))
    cand = flatten_records(json.loads(args.cand.read_text(encoding="utf-8")))
    if base.keys() != cand.keys():
        raise RuntimeError("base and candidate cover different records")
    lost: list[dict] = []
    mismatched: list[dict] = []
    gained: list[dict] = []
    for key, b in base.items():
        rb = reached(b)
        rc = reached(cand[key])
        ident = {"id": key[0], "hash_mib": key[1], "base": rb, "cand": rc}
        if rb["verified"] != rc["verified"] and rb["verified"] in ("mate", "nomate"):
            (mismatched if rc["verified"] in ("mate", "nomate") else lost).append(ident)
            continue
        if rb["verified"] == "error" and rc["verified"] != "error":
            mismatched.append(ident)
            continue
        if rb["exact"] is not None and rc["exact"] is not None and rb["exact"] != rc["exact"]:
            mismatched.append(ident)
            continue
        if (
            (rb["exact"] is not None and rc["exact"] is None)
            or (rb["restored"] and not rc["restored"])
            or (rb["cooks"] and not rc["cooks"])
        ):
            lost.append(ident)
            continue
        if (
            (rb["verified"] == "unknown" and rc["verified"] != "unknown")
            or (rb["exact"] is None and rc["exact"] is not None)
            or (not rb["restored"] and rc["restored"])
            or (not rb["cooks"] and rc["cooks"])
        ):
            gained.append(ident)
    out = {
        "base": count_reached(base),
        "cand": count_reached(cand),
        "lost": lost,
        "mismatched": mismatched,
        "gained": gained,
    }
    text = json.dumps(out, indent=2, ensure_ascii=False)
    if args.out_json:
        args.out_json.write_text(text, encoding="utf-8")
    print(text)
    return 1 if lost or mismatched else 0


def main() -> int:
    parser = argparse.ArgumentParser()
    sub = parser.add_subparsers(dest="cmd", required=True)

    p_run = sub.add_parser("run")
    p_run.add_argument(
        "--cond",
        required=True,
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
            "cond-ns",
            "cond-ms",
        ],
    )
    p_run.add_argument("--engine", type=Path, required=True)
    p_run.add_argument("--referee-engine", type=Path)
    p_run.add_argument("--eval-file", type=Path, required=True)
    p_run.add_argument("--cores", type=str, required=True)
    p_run.add_argument("--trials", type=int, default=3)
    p_run.add_argument("--ms-seconds", type=int, default=1800)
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

    p_cmp = sub.add_parser("compare")
    p_cmp.add_argument("--base", type=Path, required=True)
    p_cmp.add_argument("--cand", type=Path, required=True)
    p_cmp.add_argument("--out-json", type=Path)
    p_cmp.set_defaults(func=cmd_compare)

    args = parser.parse_args()
    return args.func(args)


if __name__ == "__main__":
    raise SystemExit(main())
