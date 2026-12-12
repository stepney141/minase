#!/usr/bin/env python3
"""詰み探索の最短手数の確定と余詰の検査（mate-search-shortest-and-cooks）の測定・照合スクリプト。

サポートするサブコマンド：
- `cond-a`: 条件A（作品集150問、目標any、nodes 2,000,000、256 MiB、JCSA）を実行し、
  基準JSONが指定されていれば全150問の結論・返却手順・経過時間を除く12統計項目の完全一致を検査する。
- `cond-a-speed`: 条件Aを同一性能コア上で基準バイナリと候補バイナリの交互測定（既定5ラウンド）で走らせ、
  12統計項目と手順の完全一致に加えて、候補の`total_us`合計の平均増加が基準5回の最大−最小以下かを判定する。
- `cond-c`: 条件C（固定局面集338局面、目標any、nodes 200,000、256 MiBおよび16 MiB）を実行し、
  必須回帰18局面・容量間反転0件・矛盾0件、および基準JSONとの12統計項目・手順の完全一致を検査する。
- `solve-123`: 条件Bで詰みを確定した123問（`all123`、`sample37`、または`holdout86`）について
  条件S・T・S16・T16・Xを実行し、`mate-stage`・`mate-stats`・`mate-shortest`・`mate-cook`を記録し、
  返却されたすべての手順および余詰手順をUSIの`position`と`state`で再生検証する。

出力CSVおよびJSONには作品集のSFENを含めない。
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
SAMPLE_37_SET = frozenset(SAMPLE_37)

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

MANDATORY_REGRESSIONS = {
    "reg_01_unanswered_check_capture_e1": ("mate", "passed", "none"),
    "reg_02_defender_captures_attacker_royal": ("nomate", "passed", "none"),
    "reg_03_attacker_two_royals_prince_survives": ("mate", "passed", "none"),
    "reg_04_lion_two_stage_capture": ("mate", "passed", "none"),
    "reg_05_l0_unsupported_lion_bare_king_reject": ("unknown", "rejected", "approx_immediate_win"),
    "reg_06_l1_senjishi_forbids_lion_capture_nomate": ("nomate", "passed", "none"),
    "reg_07_defender_promotes_prince_two_royals": ("nomate", "passed", "none"),
    "reg_08_stalemate_win_art23": ("mate", "passed", "none"),
    "reg_09_no_checking_moves_nomate": ("nomate", "passed", "none"),
    "reg_10_nonchecking_mate_excluded": ("nomate", "passed", "none"),
    "reg_11_even_length_e0_mate": ("mate", "passed", "none"),
    "reg_12_e0_immediate_win_rejects_disproof": ("unknown", "rejected", "approx_immediate_win"),
    "reg_13_e0_bare_king_capture_draw_nomate": ("nomate", "passed", "none"),
    "reg_14_r2_history_forbids_defender_escape_mate": ("mate", "passed", "none"),
    "reg_15_r1_repetition_rejects_disproof": ("unknown", "rejected", "approx_repetition"),
    "reg_16_r3_repetition_rejects_disproof": ("unknown", "rejected", "approx_repetition"),
    "reg_17_r2_history_removes_only_check_nomate": ("nomate", "passed", "none"),
    "reg_18_p2_r1_deferred_promotion_rights_mate": ("mate", "passed", "none"),
}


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
    if not line.startswith(prefix):
        raise ValueError(f"not mate-stats: {line!r}")
    tokens = line[len(prefix) :].strip().split()
    kv = parse_kv(tokens, line)
    if "error" in kv:
        if len(kv) != 1:
            raise ValueError(f"mixed error in mate-stats: {line!r}")
        if kv["error"] == "tt_alloc_failed":
            raise RuntimeError(f"tt_alloc_failed: {line!r}")
        return {"error": kv["error"]}
    if tuple(kv.keys()) != STAT_16_KEYS:
        raise ValueError(
            f"mate-stats key names/order changed: got {tuple(kv.keys())}, expected {STAT_16_KEYS}"
        )
    out: dict[str, str | int] = {}
    for k in STAT_16_KEYS:
        out[k] = int(kv[k]) if k in NUMERIC_12_KEYS else kv[k]
    return out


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


class UsiEngine:
    def __init__(
        self,
        binary: Path,
        eval_file: Path | None = None,
        hash_mib: int | None = None,
        core: str | None = None,
    ) -> None:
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
        self.read_until("usiok", "usi handshake")
        if hash_mib is not None:
            self.send(f"setoption name USI_Hash value {hash_mib}")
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
            raise RuntimeError(f"EOF from engine during {context}; stderr={stderr}")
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

    def verify_adjudication(
        self,
        rules: str,
        sfen: str | None,
        base_moves: list[str],
        attacker_color: str,
        line_moves: list[str],
        expected_plies: int,
        label: str,
    ) -> None:
        if len(line_moves) != expected_plies or expected_plies <= 0:
            raise RuntimeError(
                f"{label}: expected {expected_plies} moves, got {len(line_moves)}"
            )
        self.send(f"setoption name RuleSet value {rules}")
        pos_base = f"position sfen {sfen}" if sfen else "position startpos"

        # expected_plies - 1 手目までは ongoing であること
        self.send("usinewgame")
        prefix_all = base_moves + line_moves[:-1]
        if prefix_all:
            self.send(f"{pos_base} moves {' '.join(prefix_all)}")
        else:
            self.send(pos_base)
        self.send("state")
        st_before = self.read_until("state", f"{label} before end")[-1]
        if not st_before.endswith(" status ongoing"):
            raise RuntimeError(f"{label}: ended early before ply {expected_plies}: {st_before}")

        # expected_plies 手目でちょうど攻め方の勝ちになること
        self.send("usinewgame")
        full_all = base_moves + line_moves
        self.send(f"{pos_base} moves {' '.join(full_all)}")
        self.send("state")
        st_end = self.read_until("state", f"{label} at end")[-1]
        if f" status win {attacker_color} " not in st_end:
            raise RuntimeError(
                f"{label}: expected win for {attacker_color} at ply {expected_plies}, got {st_end}"
            )

    def close(self) -> None:
        if self.proc.poll() is None:
            try:
                self.send("quit")
                self.proc.wait(timeout=5)
            except Exception:
                self.proc.kill()


def assert_deterministic_match(curr_records: list[dict], base_records: list[dict], label: str) -> None:
    if len(curr_records) != len(base_records):
        raise RuntimeError(f"{label}: count mismatch {len(curr_records)} vs {len(base_records)}")
    base_by_id = {r["id"]: r for r in base_records}
    diffs: list[str] = []
    for rec in curr_records:
        pid = rec["id"]
        base = base_by_id[pid]
        if rec["checkmate"] != base["checkmate"]:
            diffs.append(f"{pid}: checkmate {rec['checkmate']!r} != {base['checkmate']!r}")
            continue
        cs = rec["stats"]
        bs = base["stats"]
        if "error" in cs or "error" in bs:
            if cs != bs:
                diffs.append(f"{pid}: error {cs} != {bs}")
            continue
        for k in DETERMINISTIC_12_KEYS:
            if cs[k] != bs[k]:
                diffs.append(f"{pid}: stat {k} {cs[k]} != {bs[k]}")
    if diffs:
        preview = "\n  ".join(diffs[:20])
        raise RuntimeError(f"{label}: {len(diffs)} deterministic mismatches:\n  {preview}")


def run_any_position(
    eng: UsiEngine,
    item_id: str,
    rules: str,
    sfen: str | None,
    moves: list[str],
    go_cmd: str,
    set_goal_any: bool,
) -> dict:
    if set_goal_any:
        eng.send("setoption name MateGoal value any")
    eng.send(f"setoption name RuleSet value {rules}")
    eng.send("isready")
    eng.read_until("readyok", f"isready {item_id}")
    eng.send("usinewgame")
    pos_cmd = f"position sfen {sfen}" if sfen else "position startpos"
    if moves:
        pos_cmd += " moves " + " ".join(moves)
    eng.send(pos_cmd)
    t0 = time.perf_counter_ns()
    eng.send(go_cmd)
    lines = eng.read_until("checkmate", f"go mate {item_id}")
    wall_us = (time.perf_counter_ns() - t0) // 1_000

    # 目標anyでは余分な mate-stage / mate-shortest / mate-cook 行が出ていないことも検査する
    for l in lines:
        if l.startswith(
            ("info string mate-stage ", "info string mate-shortest ", "info string mate-cook ")
        ):
            raise RuntimeError(f"{item_id}: unexpected extra info line in any mode: {l!r}")
    stats_lines = [l for l in lines if l.startswith("info string mate-stats ")]
    if len(stats_lines) != 1 or lines[-2] != stats_lines[0]:
        raise RuntimeError(f"{item_id}: expected 1 mate-stats right before checkmate: {lines}")
    stats = parse_mate_stats(stats_lines[0])
    if int(stats.get("contradictions", 0)) != 0:
        raise RuntimeError(f"{item_id}: contradictions != 0 in {stats_lines[0]}")
    checkmate = lines[-1]
    ans = checkmate.split()[1:]
    return {
        "id": item_id,
        "rules": rules,
        "checkmate": checkmate,
        "moves": ans if stats.get("verified") == "mate" else [],
        "stats": stats,
        "wall_us": wall_us,
    }


def cmd_cond_a(args: argparse.Namespace) -> int:
    with args.positions.open("r", encoding="utf-8", newline="") as fh:
        rows = list(csv.DictReader(fh))
    core_list = [c.strip() for c in args.cores.split(",") if c.strip()]
    cores_q: queue.Queue[str] = queue.Queue()
    for c in core_list:
        cores_q.put(c)
    go_cmd = f"go mate infinite nodes {args.nodes}"

    def solve_one(row: dict[str, str]) -> dict:
        core = cores_q.get()
        try:
            eng = UsiEngine(args.engine, args.eval_file, args.hash_mib, core=core)
            try:
                rec = run_any_position(
                    eng,
                    row["id"],
                    args.rules,
                    row["sfen"],
                    [],
                    go_cmd,
                    args.set_goal_any,
                )
            finally:
                eng.close()
            rec["limit"] = int(row["limit"])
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

    if args.baseline_json:
        with args.baseline_json.open("r", encoding="utf-8") as fh:
            base_data = json.load(fh)
        assert_deterministic_match(records, base_data["records"], "Condition A")
        print("Condition A: ALL 150 positions match baseline on checkmate moves and 12 stats!")

    summary = {
        "count": len(records),
        "verified_counts": dict(Counter(r["stats"]["verified"] for r in records)),
        "visits_total": sum(int(r["stats"]["visits"]) for r in records),
        "nodes_total": sum(int(r["stats"]["nodes"]) for r in records),
        "verifier_positions_total": sum(int(r["stats"]["verifier_positions"]) for r in records),
        "reuses_total": sum(int(r["stats"]["reuses"]) for r in records),
        "contradictions_total": sum(int(r["stats"]["contradictions"]) for r in records),
        "total_us_sum": sum(int(r["stats"]["total_us"]) for r in records),
        "wall_s": wall_s,
    }
    print(f"Condition A summary: {summary}")
    if args.out_json:
        args.out_json.parent.mkdir(parents=True, exist_ok=True)
        with args.out_json.open("w", encoding="utf-8") as fh:
            json.dump({"summary": summary, "records": records}, fh, indent=2, ensure_ascii=False)
    return 0


def cmd_cond_a_speed(args: argparse.Namespace) -> int:
    with args.positions.open("r", encoding="utf-8", newline="") as fh:
        rows = list(csv.DictReader(fh))
    go_cmd = f"go mate infinite nodes {args.nodes}"

    def run_pass(binary: Path, set_goal_any: bool) -> tuple[int, list[dict]]:
        # 1プロセス内で150問を順に実行し、プロセス起動と大容量確保の雑音を抑えつつエンジン報告のtotal_us合計を測る
        eng = UsiEngine(binary, args.eval_file, args.hash_mib, core=str(args.core))
        try:
            recs = [
                run_any_position(
                    eng, r["id"], args.rules, r["sfen"], [], go_cmd, set_goal_any
                )
                for r in rows
            ]
        finally:
            eng.close()
        return sum(int(r["stats"]["total_us"]) for r in recs), recs

    # ウォームアップ 1回ずつ
    _, base_ref = run_pass(args.baseline_engine, False)
    _, cand_ref = run_pass(args.candidate_engine, args.set_goal_any)
    assert_deterministic_match(cand_ref, base_ref, "Condition A warmup")

    base_totals: list[int] = []
    cand_totals: list[int] = []
    for rnd in range(args.rounds):
        if rnd % 2 == 0:
            b_us, b_recs = run_pass(args.baseline_engine, False)
            c_us, c_recs = run_pass(args.candidate_engine, args.set_goal_any)
        else:
            c_us, c_recs = run_pass(args.candidate_engine, args.set_goal_any)
            b_us, b_recs = run_pass(args.baseline_engine, False)
        assert_deterministic_match(b_recs, base_ref, f"baseline round {rnd + 1}")
        assert_deterministic_match(c_recs, base_ref, f"candidate round {rnd + 1}")
        base_totals.append(b_us)
        cand_totals.append(c_us)
        print(
            f"Round {rnd + 1}/{args.rounds}: baseline={b_us/1e6:.4f}s candidate={c_us/1e6:.4f}s "
            f"diff={(c_us - b_us)/1e6:+.4f}s",
            flush=True,
        )

    base_mean = statistics.mean(base_totals)
    cand_mean = statistics.mean(cand_totals)
    base_span = max(base_totals) - min(base_totals)
    mean_increase = cand_mean - base_mean
    passed = mean_increase <= base_span
    result = {
        "rounds": args.rounds,
        "core": args.core,
        "baseline_total_us": base_totals,
        "candidate_total_us": cand_totals,
        "baseline_mean_us": base_mean,
        "candidate_mean_us": cand_mean,
        "baseline_span_us": base_span,
        "mean_increase_us": mean_increase,
        "passed": passed,
    }
    print(
        f"Speed check: base_mean={base_mean/1e6:.4f}s (span={base_span/1e6:.4f}s), "
        f"cand_mean={cand_mean/1e6:.4f}s, increase={mean_increase/1e6:+.4f}s -> passed={passed}"
    )
    if args.out_json:
        args.out_json.parent.mkdir(parents=True, exist_ok=True)
        with args.out_json.open("w", encoding="utf-8") as fh:
            json.dump(result, fh, indent=2, ensure_ascii=False)
    if not passed:
        raise RuntimeError(
            f"Condition A mean increase {mean_increase} us exceeds baseline span {base_span} us"
        )
    return 0


def cmd_cond_c(args: argparse.Namespace) -> int:
    with args.corpus.open("r", encoding="utf-8") as fh:
        corpus_data = json.load(fh)
    positions = corpus_data["positions"] if isinstance(corpus_data, dict) else corpus_data
    hash_mibs = [int(x.strip()) for x in args.hash_mibs.split(",") if x.strip()]
    go_cmd = f"go mate infinite nodes {args.nodes}"

    by_hash: dict[str, list[dict]] = {}
    summaries: dict[str, dict] = {}
    for hm in hash_mibs:
        eng = UsiEngine(args.engine, args.eval_file, hm, core=str(args.core))
        recs: list[dict] = []
        try:
            for item in positions:
                pid = item["id"]
                rules = item["rules"]
                sfen = item.get("base_sfen") if "base_sfen" in item else item.get("sfen")
                moves = item.get("moves", [])
                rec = run_any_position(
                    eng, pid, rules, sfen, moves, go_cmd, args.set_goal_any
                )
                recs.append(rec)
        finally:
            eng.close()

        # 必須回帰18局面の検査
        rec_by_id = {r["id"]: r for r in recs}
        for reg_id, expected in MANDATORY_REGRESSIONS.items():
            st = rec_by_id[reg_id]["stats"]
            actual = (st["verified"], st["verification"], st["reason"])
            if actual != expected:
                raise RuntimeError(
                    f"Condition C ({hm} MiB): regression {reg_id} got {actual}, expected {expected}"
                )

        regular = [r for r in recs if "error" not in r["stats"]]
        by_hash[str(hm)] = recs
        summaries[str(hm)] = {
            "total": len(recs),
            "regular": len(regular),
            "unsupported": len(recs) - len(regular),
            "verified_counts": dict(Counter(r["stats"]["verified"] for r in regular)),
            "visits_total": sum(int(r["stats"]["visits"]) for r in regular),
            "nodes_total": sum(int(r["stats"]["nodes"]) for r in regular),
            "verifier_positions_total": sum(
                int(r["stats"]["verifier_positions"]) for r in regular
            ),
            "reuses_total": sum(int(r["stats"]["reuses"]) for r in regular),
            "contradictions_total": sum(
                int(r["stats"]["contradictions"]) for r in regular
            ),
            "total_us_sum": sum(int(r["stats"]["total_us"]) for r in regular),
        }
        print(f"Condition C ({hm} MiB): {summaries[str(hm)]}")

    # 256 MiB と 16 MiB の間の mate/nomate 反転検査
    if len(hash_mibs) >= 2:
        first_recs = {r["id"]: r for r in by_hash[str(hash_mibs[0])]}
        for hm in hash_mibs[1:]:
            for r in by_hash[str(hm)]:
                v0 = first_recs[r["id"]]["stats"].get("verified")
                v1 = r["stats"].get("verified")
                if {v0, v1} == {"mate", "nomate"}:
                    raise RuntimeError(f"Condition C capacity flip on {r['id']}: {v0} vs {v1}")

    if args.baseline_json:
        with args.baseline_json.open("r", encoding="utf-8") as fh:
            base_data = json.load(fh)
        for hm in hash_mibs:
            key = str(hm)
            assert_deterministic_match(
                by_hash[key], base_data["by_hash"][key], f"Condition C ({hm} MiB)"
            )
        print("Condition C: ALL 338 positions at all capacities match baseline!")

    if args.out_json:
        args.out_json.parent.mkdir(parents=True, exist_ok=True)
        with args.out_json.open("w", encoding="utf-8") as fh:
            json.dump({"summaries": summaries, "by_hash": by_hash}, fh, indent=2, ensure_ascii=False)
    return 0


def attacker_from_sfen(sfen: str) -> str:
    parts = sfen.split()
    return "black" if parts[1] == "b" else "white"


def cmd_solve_123(args: argparse.Namespace) -> int:
    with args.cond_b_csv.open("r", encoding="utf-8", newline="") as fh:
        mate_ids_ordered = [
            r["id"] for r in csv.DictReader(fh) if r["verified"] == "mate"
        ]
    if len(mate_ids_ordered) != 123:
        raise RuntimeError(f"expected 123 mate problems in cond-b CSV, got {len(mate_ids_ordered)}")

    if args.subset == "sample37":
        selected_ids = [pid for pid in mate_ids_ordered if pid in SAMPLE_37_SET]
        assert len(selected_ids) == 37
    elif args.subset == "holdout86":
        selected_ids = [pid for pid in mate_ids_ordered if pid not in SAMPLE_37_SET]
        assert len(selected_ids) == 86
    else:
        selected_ids = mate_ids_ordered

    with args.positions.open("r", encoding="utf-8", newline="") as fh:
        pos_by_id = {r["id"]: r for r in csv.DictReader(fh)}
    rows = [pos_by_id[pid] for pid in selected_ids]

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

    def solve_one(row: dict[str, str]) -> dict:
        core = cores_q.get()
        pid = row["id"]
        sfen = row["sfen"]
        coll_plies = int(row["limit"])
        attacker = attacker_from_sfen(sfen)
        try:
            eng = UsiEngine(args.engine, args.eval_file, args.hash_mib, core=core)
            try:
                eng.send(f"setoption name RuleSet value {args.rules}")
                eng.send(f"setoption name MateGoal value {args.goal}")
                if args.goal == "shortest_and_cooks":
                    eng.send(
                        f"setoption name MateCookExtraPlies value {args.cook_extra_plies}"
                    )
                    eng.send(
                        f"setoption name MateCookFinalMove value {'true' if args.cook_final_move else 'false'}"
                    )
                eng.send("isready")
                eng.read_until("readyok", f"isready {pid}")
                eng.send("usinewgame")
                eng.send(f"position sfen {sfen}")
                t0 = time.perf_counter_ns()
                eng.send(go_cmd)
                lines = eng.read_until("checkmate", f"go mate {pid}")
                wall_us = (time.perf_counter_ns() - t0) // 1_000
            finally:
                eng.close()

            stages = [
                parse_mate_stage(l) for l in lines if l.startswith("info string mate-stage ")
            ]
            stats_lines = [l for l in lines if l.startswith("info string mate-stats ")]
            shortest_lines = [
                l for l in lines if l.startswith("info string mate-shortest ")
            ]
            cook_lines = [l for l in lines if l.startswith("info string mate-cook ")]
            checkmate = lines[-1]

            if len(stats_lines) != 1:
                raise RuntimeError(f"{pid}: expected 1 mate-stats line, got {lines}")
            stats = parse_mate_stats(stats_lines[0])
            if int(stats.get("contradictions", 0)) != 0:
                raise RuntimeError(f"{pid}: contradictions != 0 in {stats_lines[0]}")

            if stats.get("reason") == "contradiction":
                raise RuntimeError(f"{pid}: reason=contradiction in {stats_lines[0]}")
            shortest = parse_mate_shortest(shortest_lines[0]) if shortest_lines else None
            cook = parse_mate_cook(cook_lines[0]) if cook_lines else None
            if shortest and shortest.get("reason") == "contradiction":
                raise RuntimeError(f"{pid}: shortest reason=contradiction in {shortest_lines[0]}")
            if cook and cook.get("reason") == "contradiction":
                raise RuntimeError(f"{pid}: cook reason=contradiction in {cook_lines[0]}")
            if args.goal == "shortest" and cook_lines:
                raise RuntimeError(f"{pid}: unexpected mate-cook line for goal=shortest: {cook_lines}")

            tokens = checkmate.split()[1:]
            has_moves = tokens not in (["nomate"], ["timeout"], ["notimplemented"])
            moves = tokens if has_moves else []

            if stats["verified"] == "mate":
                if len(shortest_lines) != 1 or shortest is None:
                    raise RuntimeError(f"{pid}: expected 1 mate-shortest line: {lines}")
                if not has_moves:
                    raise RuntimeError(f"{pid}: expected checkmate moves, got {checkmate}")
                ver = UsiEngine(args.engine, eval_file=None, hash_mib=None, core=core)
                try:
                    ver.verify_adjudication(
                        args.rules,
                        sfen,
                        [],
                        attacker,
                        moves,
                        int(shortest["plies"]),
                        f"{pid} checkmate",
                    )
                    if args.goal == "shortest_and_cooks":
                        if len(cook_lines) != 1 or cook is None:
                            raise RuntimeError(f"{pid}: expected 1 mate-cook line: {lines}")
                        if cook["status"] == "found":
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
                                raise RuntimeError(f"{pid}: invalid cook divergence at ply {p}")
                            ver.verify_adjudication(
                                args.rules,
                                sfen,
                                [],
                                attacker,
                                cook_moves,
                                cook_plies,
                                f"{pid} cook",
                            )
                finally:
                    ver.close()

            stage_first: dict[str, dict] = {}
            for st in stages:
                name = str(st["name"])
                if name not in stage_first:
                    stage_first[name] = st

            rec = {
                "id": pid,
                "in_sample37": pid in SAMPLE_37_SET,
                "collection_plies": coll_plies,
                "verified": stats["verified"],
                "shortest_status": shortest["status"] if shortest else None,
                "shortest_plies": shortest["plies"] if shortest else None,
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
                "stages": stages,
                "exists_visits": stage_first.get("exists", {}).get("visits"),
                "exists_us": stage_first.get("exists", {}).get("time_us"),
                "shortest_visits": stage_first.get("shortest", {}).get("visits"),
                "shortest_us": stage_first.get("shortest", {}).get("time_us"),
                "main_line_visits": stage_first.get("main_line", {}).get("visits"),
                "main_line_us": stage_first.get("main_line", {}).get("time_us"),
                "cooks_visits": stage_first.get("cooks", {}).get("visits"),
                "cooks_us": stage_first.get("cooks", {}).get("time_us"),
                "stats": stats,
                "wall_us": wall_us,
                "moves": moves,
                "cook_moves": cook.get("moves", []) if cook else [],
            }
            print(
                f"[{pid}] {'S37' if rec['in_sample37'] else 'H86'} coll={coll_plies} "
                f"shortest={rec['shortest_status']}:{rec['shortest_plies']} "
                f"line={rec['line_status']} cook={rec['cook_status']} "
                f"visits={stats['visits']} total_s={int(stats['total_us'])/1e6:.3f}",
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

    def summarize_group(recs: list[dict]) -> dict:
        cook_c = Counter(r["cook_status"] for r in recs if r["cook_status"] is not None)
        return {
            "count": len(recs),
            "exists_mate": sum(1 for r in recs if r["verified"] == "mate"),
            "shortest_exact": sum(1 for r in recs if r["shortest_status"] == "exact"),
            "main_line_restored": sum(1 for r in recs if r["line_status"] == "restored"),
            "cook_decided": cook_c["found"] + cook_c["none"],
            "cook_counts": dict(cook_c),
            "contradictions": sum(int(r["stats"]["contradictions"]) for r in recs),
            "visits_total": sum(int(r["stats"]["visits"]) for r in recs),
            "total_us_sum": sum(int(r["stats"]["total_us"]) for r in recs),
        }

    summary = {
        "subset": args.subset,
        "goal": args.goal,
        "hash_mib": args.hash_mib,
        "nodes": args.nodes,
        "time_ms": args.time_ms,
        "cook_extra_plies": args.cook_extra_plies,
        "cook_final_move": args.cook_final_move,
        "wall_s": wall_s,
        "all": summarize_group(records),
        "sample37": summarize_group([r for r in records if r["in_sample37"]]),
        "holdout86": summarize_group([r for r in records if not r["in_sample37"]]),
    }

    if args.compare_capacity_json:
        with args.compare_capacity_json.open("r", encoding="utf-8") as fh:
            other_data = json.load(fh)
        other_by_id = {r["id"]: r for r in other_data["records"]}
        shortest_compared = 0
        cook_same_main_line_compared = 0
        for r in records:
            pid = r["id"]
            if pid not in other_by_id:
                continue
            o = other_by_id[pid]
            if r["shortest_status"] == "exact" and o["shortest_status"] == "exact":
                shortest_compared += 1
                if r["shortest_plies"] != o["shortest_plies"]:
                    raise RuntimeError(
                        f"Capacity shortest mismatch on {pid}: {r['shortest_plies']} vs {o['shortest_plies']}"
                    )
            if (
                r["line_status"] == "restored"
                and o["line_status"] == "restored"
                and r["moves"] == o["moves"]
                and r["cook_status"] in ("found", "none")
                and o["cook_status"] in ("found", "none")
            ):
                cook_same_main_line_compared += 1
                if r["cook_status"] != o["cook_status"]:
                    raise RuntimeError(
                        f"Capacity cook flip on same main line {pid}: {r['cook_status']} vs {o['cook_status']}"
                    )
        summary["capacity_comparison"] = {
            "shortest_both_exact_matched": shortest_compared,
            "cook_same_main_line_both_decided_matched": cook_same_main_line_compared,
        }

    print(f"Summary ({args.subset}): {json.dumps(summary, ensure_ascii=False)}")

    if args.out_json:
        args.out_json.parent.mkdir(parents=True, exist_ok=True)
        with args.out_json.open("w", encoding="utf-8") as fh:
            json.dump({"summary": summary, "records": records}, fh, indent=2, ensure_ascii=False)

    if args.out_csv:
        args.out_csv.parent.mkdir(parents=True, exist_ok=True)
        fields = [
            "id",
            "in_sample37",
            "collection_plies",
            "verified",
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
            "exists_visits",
            "exists_us",
            "shortest_visits",
            "shortest_us",
            "main_line_visits",
            "main_line_us",
            "cooks_visits",
            "cooks_us",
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
            "cook_moves",
        ]
        with args.out_csv.open("w", encoding="utf-8", newline="") as fh:
            w = csv.DictWriter(fh, fieldnames=fields)
            w.writeheader()
            for r in records:
                st = r["stats"]
                row_out = {
                    k: ("" if r.get(k) is None else r.get(k))
                    for k in fields
                    if k not in ("visits", "nodes", "research_nodes", "verifier_positions", "store_failures", "researches", "contradictions", "reuses", "total_us", "moves", "cook_moves")
                }
                for sk in ("visits", "nodes", "research_nodes", "verifier_positions", "store_failures", "researches", "contradictions", "reuses", "total_us"):
                    row_out[sk] = st[sk]
                row_out["moves"] = " ".join(r["moves"])
                row_out["cook_moves"] = " ".join(r["cook_moves"])
                w.writerow(row_out)
    return 0


def build_parser() -> argparse.ArgumentParser:
    p = argparse.ArgumentParser(description=__doc__)
    sub = p.add_subparsers(dest="cmd", required=True)

    ca = sub.add_parser("cond-a")
    ca.add_argument("--engine", type=Path, required=True)
    ca.add_argument("--eval-file", type=Path, required=True)
    ca.add_argument("--positions", type=Path, required=True)
    ca.add_argument("--rules", default="JCSA")
    ca.add_argument("--hash-mib", type=int, default=256)
    ca.add_argument("--nodes", type=int, default=2000000)
    ca.add_argument("--cores", default="0,1,2,3,4,5,6,7")
    ca.add_argument("--set-goal-any", action="store_true")
    ca.add_argument("--baseline-json", type=Path, default=None)
    ca.add_argument("--out-json", type=Path, default=None)

    cas = sub.add_parser("cond-a-speed")
    cas.add_argument("--baseline-engine", type=Path, required=True)
    cas.add_argument("--candidate-engine", type=Path, required=True)
    cas.add_argument("--eval-file", type=Path, required=True)
    cas.add_argument("--positions", type=Path, required=True)
    cas.add_argument("--rules", default="JCSA")
    cas.add_argument("--hash-mib", type=int, default=256)
    cas.add_argument("--nodes", type=int, default=2000000)
    cas.add_argument("--core", type=int, default=0)
    cas.add_argument("--rounds", type=int, default=5)
    cas.add_argument("--set-goal-any", action="store_true")
    cas.add_argument("--out-json", type=Path, default=None)

    cc = sub.add_parser("cond-c")
    cc.add_argument("--engine", type=Path, required=True)
    cc.add_argument("--eval-file", type=Path, required=True)
    cc.add_argument("--corpus", type=Path, required=True)
    cc.add_argument("--nodes", type=int, default=200000)
    cc.add_argument("--hash-mibs", default="256,16")
    cc.add_argument("--core", type=int, default=0)
    cc.add_argument("--set-goal-any", action="store_true")
    cc.add_argument("--baseline-json", type=Path, default=None)
    cc.add_argument("--out-json", type=Path, default=None)

    cs = sub.add_parser("solve-123")
    cs.add_argument("--engine", type=Path, required=True)
    cs.add_argument("--eval-file", type=Path, required=True)
    cs.add_argument("--positions", type=Path, required=True)
    cs.add_argument("--cond-b-csv", type=Path, required=True)
    cs.add_argument(
        "--subset", choices=["sample37", "holdout86", "all123"], required=True
    )
    cs.add_argument("--rules", default="JCSA")
    cs.add_argument("--hash-mib", type=int, default=1024)
    cs.add_argument(
        "--goal", choices=["shortest", "shortest_and_cooks"], required=True
    )
    cs.add_argument("--nodes", type=int, default=None)
    cs.add_argument("--time-ms", type=int, default=None)
    cs.add_argument("--cores", default="0,1,2,3,4,5,6,7")
    cs.add_argument("--cook-extra-plies", type=int, default=0)
    cs.add_argument(
        "--cook-final-move", type=lambda s: s.lower() == "true", default=False
    )
    cs.add_argument("--compare-capacity-json", type=Path, default=None)
    cs.add_argument("--out-csv", type=Path, default=None)
    cs.add_argument("--out-json", type=Path, default=None)
    return p


def main() -> int:
    args = build_parser().parse_args()
    if args.cmd == "cond-a":
        return cmd_cond_a(args)
    if args.cmd == "cond-a-speed":
        return cmd_cond_a_speed(args)
    if args.cmd == "cond-c":
        return cmd_cond_c(args)
    if args.cmd == "solve-123":
        return cmd_solve_123(args)
    raise AssertionError(args.cmd)


if __name__ == "__main__":
    raise SystemExit(main())
