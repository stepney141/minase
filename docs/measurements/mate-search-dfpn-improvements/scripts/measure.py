#!/usr/bin/env python3
"""詰み探索の改良（mate-search-dfpn-improvements）の条件A・B・C・D測定と前後比較を行うスクリプト。

- `info string mate-stats` の各項目は位置ではなくキー名で読み、`reuses` がある出力もない出力も受理する。
- 条件A・B・D（作品集 CSV）では問題ごとの結果と理由を CSV に保存し、重複除去後の144問・現行比較・fmcs比較・前フェーズとの結論比較を JSON に保存する。
- 条件C（固定局面集 338局面）では置換表容量ごと（256 MiB と 16 MiB）に局面ごとの結果と理由をすべて JSON に保存し、必須回帰18局面の検査・容量間の反転検査・前フェーズとの結論比較を行う。
"""

from __future__ import annotations

import argparse
import csv
import json
import queue
import statistics
import subprocess
import sys
import time
from collections import Counter, defaultdict
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

REQUIRED_STAT_KEYS = {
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
    "core_us",
    "verify_us",
    "research_us",
    "total_us",
}
OPTIONAL_STAT_KEYS = {"reuses"}
NUMERIC_STAT_KEYS = (REQUIRED_STAT_KEYS - {"verified", "core", "verification", "reason"}) | OPTIONAL_STAT_KEYS

VERIFIED_VALUES = {"mate", "nomate", "unknown"}
CORE_VALUES = {"mate", "nomate", "unknown"}
VERIFICATION_REASONS = {
    "passed": {"none"},
    "rejected": {
        "contradiction",
        "approx_immediate_win",
        "approx_immediate_draw",
        "approx_repetition",
        "approx_max_ply",
    },
    "incomplete": {
        "stopped",
        "timeout",
        "node_budget",
        "max_ply",
        "two_royals",
        "no_witness",
    },
    "not_started": {"stopped", "timeout", "node_budget"},
}
UNSUPPORTED_ERRORS = {
    "invalid_defender_royals",
    "no_legal_moves",
}

MANDATORY_REGRESSIONS_BASE = {
    "reg_01_unanswered_check_capture_e1": ("mate", "passed", "none"),
    "reg_02_defender_captures_attacker_royal": ("nomate", "passed", "none"),
    "reg_03_attacker_two_royals_prince_survives": ("mate", "passed", "none"),
    "reg_04_lion_two_stage_capture": ("mate", "passed", "none"),
    "reg_05_l0_unsupported_lion_bare_king_reject": ("unknown", "rejected", "approx_immediate_win"),
    "reg_06_l1_senjishi_forbids_lion_capture_nomate": ("nomate", "passed", "none"),
    "reg_07_defender_promotes_prince_two_royals": ("unknown", "incomplete", "two_royals"),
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


def parse_mate_stats(line: str, allow_two_royals: bool = True) -> dict[str, str | int]:
    prefix = "info string mate-stats "
    if not line.startswith(prefix):
        raise ValueError(f"not a mate-stats line: {line!r}")
    tokens = line[len(prefix) :].strip().split()
    if not tokens:
        raise ValueError("empty mate-stats line")
    parsed: dict[str, str] = {}
    for tok in tokens:
        if "=" not in tok:
            raise ValueError(f"malformed token {tok!r} in {line!r}")
        k, v = tok.split("=", 1)
        if k in parsed:
            raise ValueError(f"duplicate key {k!r} in {line!r}")
        parsed[k] = v

    if "error" in parsed:
        if len(parsed) != 1:
            raise ValueError(f"error mixed with regular keys in {line!r}")
        err = parsed["error"]
        if err == "tt_alloc_failed":
            raise RuntimeError(f"resource failure in mate search: {line}")
        if err not in UNSUPPORTED_ERRORS:
            raise ValueError(f"unknown mate-stats error {err!r} in {line!r}")
        return {"error": err}

    keys = set(parsed.keys())
    missing = REQUIRED_STAT_KEYS - keys
    extra = keys - (REQUIRED_STAT_KEYS | OPTIONAL_STAT_KEYS)
    if missing or extra:
        raise ValueError(f"mate-stats keys mismatch (missing={missing}, extra={extra}) in {line!r}")

    if parsed["verified"] not in VERIFIED_VALUES:
        raise ValueError(f"invalid verified={parsed['verified']!r}")
    if parsed["core"] not in CORE_VALUES:
        raise ValueError(f"invalid core={parsed['core']!r}")
    ver = parsed["verification"]
    if ver not in VERIFICATION_REASONS:
        raise ValueError(f"invalid verification={ver!r}")
    reason = parsed["reason"]
    if reason not in VERIFICATION_REASONS[ver]:
        raise ValueError(f"invalid reason={reason!r} for verification={ver!r}")
    if not allow_two_royals and reason == "two_royals":
        raise ValueError(f"two_royals reason is removed in this phase: {line!r}")

    result: dict[str, str | int] = {
        "verified": parsed["verified"],
        "core": parsed["core"],
        "verification": ver,
        "reason": reason,
    }
    for num_key in sorted(NUMERIC_STAT_KEYS):
        if num_key in parsed:
            val = int(parsed[num_key])
            if val < 0:
                raise ValueError(f"negative numeric stat {num_key}={val}")
            result[num_key] = val
    return result


class UsiEngine:
    def __init__(self, binary: Path, eval_file: Path, hash_mib: int, core: str | None = None) -> None:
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
        self.read_until("usiok", context="usi handshake")
        self.send(f"setoption name USI_Hash value {hash_mib}")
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
        lines = []
        while True:
            line = self.read_line(context)
            lines.append(line)
            if line == prefix or line.startswith(prefix + " "):
                return lines

    def run_position(
        self,
        item_id: str,
        rules: str,
        sfen: str | None,
        moves: list[str],
        go_cmd: str,
        allow_two_royals: bool,
    ) -> dict:
        ctx = f"position {item_id}"
        self.send(f"setoption name RuleSet value {rules}")
        self.send("isready")
        self.read_until("readyok", context=f"isready for {ctx}")
        self.send("usinewgame")
        pos_cmd = f"position sfen {sfen}" if sfen else "position startpos"
        if moves:
            pos_cmd += " moves " + " ".join(moves)
        self.send(pos_cmd)

        t0 = time.perf_counter_ns()
        self.send(go_cmd)
        lines = self.read_until("checkmate", context=f"go mate for {ctx}")
        wall_us = (time.perf_counter_ns() - t0) // 1_000

        checkmate_line = lines[-1]
        stats_lines = [l for l in lines if l.startswith("info string mate-stats ")]
        if len(stats_lines) != 1 or lines[-2] != stats_lines[0]:
            raise RuntimeError(
                f"expected exactly one mate-stats line immediately before checkmate in {ctx}: {lines}"
            )
        stats = parse_mate_stats(stats_lines[0], allow_two_royals=allow_two_royals)
        answer = checkmate_line.split()[1:]
        return {
            "id": item_id,
            "rules": rules,
            "checkmate": checkmate_line,
            "mate_len": len(answer) if stats.get("verified") == "mate" else None,
            "moves": answer if stats.get("verified") == "mate" else [],
            "wall_us": wall_us,
            "stats": stats,
        }

    def close(self) -> None:
        if self.proc.poll() is None:
            try:
                self.send("quit")
                self.proc.wait(timeout=5)
            except Exception:
                self.proc.kill()


def compare_with_previous(curr_by_id: dict[str, dict], prev_by_id: dict[str, dict]) -> dict:
    flips = []
    regressed_to_unknown = []
    newly_solved = []
    for item_id, curr in sorted(curr_by_id.items()):
        if item_id not in prev_by_id:
            continue
        prev = prev_by_id[item_id]
        v_prev = prev["stats"].get("verified", "unknown")
        v_curr = curr["stats"].get("verified", "unknown")
        if {v_prev, v_curr} == {"mate", "nomate"}:
            flips.append(
                {
                    "id": item_id,
                    "prev": v_prev,
                    "curr": v_curr,
                    "prev_reason": prev["stats"].get("reason"),
                    "curr_reason": curr["stats"].get("reason"),
                }
            )
        elif v_prev in ("mate", "nomate") and v_curr == "unknown":
            regressed_to_unknown.append(
                {
                    "id": item_id,
                    "prev": v_prev,
                    "curr_core": curr["stats"].get("core"),
                    "curr_verification": curr["stats"].get("verification"),
                    "curr_reason": curr["stats"].get("reason"),
                }
            )
        elif v_prev == "unknown" and v_curr in ("mate", "nomate"):
            newly_solved.append(
                {
                    "id": item_id,
                    "curr": v_curr,
                    "prev_core": prev["stats"].get("core"),
                    "prev_verification": prev["stats"].get("verification"),
                    "prev_reason": prev["stats"].get("reason"),
                }
            )
    return {
        "compared_count": sum(1 for k in curr_by_id if k in prev_by_id),
        "mate_nomate_flips_count": len(flips),
        "mate_nomate_flips": flips,
        "regressed_to_unknown_count": len(regressed_to_unknown),
        "regressed_to_unknown": regressed_to_unknown,
        "newly_solved_count": len(newly_solved),
        "newly_solved": newly_solved,
    }


def summarize_records(records: list[dict]) -> dict:
    regular = [r for r in records if "error" not in r["stats"]]
    unsupported = [r for r in records if "error" in r["stats"]]
    verified_counts = Counter(r["stats"]["verified"] for r in regular)
    core_counts = Counter(r["stats"]["core"] for r in regular)
    has_reuses = any("reuses" in r["stats"] for r in regular)

    totals: dict[str, int | float] = {
        "visits": sum(int(r["stats"]["visits"]) for r in regular),
        "nodes": sum(int(r["stats"]["nodes"]) for r in regular),
        "research_nodes": sum(int(r["stats"]["research_nodes"]) for r in regular),
        "verifier_positions": sum(int(r["stats"]["verifier_positions"]) for r in regular),
        "store_failures": sum(int(r["stats"]["store_failures"]) for r in regular),
        "researches": sum(int(r["stats"]["researches"]) for r in regular),
        "contradictions": sum(int(r["stats"]["contradictions"]) for r in regular),
        "core_us": sum(int(r["stats"]["core_us"]) for r in regular),
        "verify_us": sum(int(r["stats"]["verify_us"]) for r in regular),
        "research_us": sum(int(r["stats"]["research_us"]) for r in regular),
        "total_us": sum(int(r["stats"]["total_us"]) for r in regular),
        "wall_us": sum(int(r["wall_us"]) for r in records),
    }
    if has_reuses:
        totals["reuses"] = sum(int(r["stats"].get("reuses", 0)) for r in regular)
    total_us = int(totals["total_us"])
    totals["nodes_per_sec"] = (int(totals["nodes"]) * 1_000_000 / total_us) if total_us > 0 else 0.0
    totals["visits_per_sec"] = (int(totals["visits"]) * 1_000_000 / total_us) if total_us > 0 else 0.0

    ver_by_claim = {}
    for claim in ("mate", "nomate"):
        started = [
            r for r in regular if r["stats"]["core"] == claim and r["stats"]["verification"] != "not_started"
        ]
        ver_by_claim[claim] = {
            "started": len(started),
            "passed": sum(1 for r in started if r["stats"]["verification"] == "passed"),
            "rejected": sum(1 for r in started if r["stats"]["verification"] == "rejected"),
            "incomplete": sum(1 for r in started if r["stats"]["verification"] == "incomplete"),
            "rejected_reasons": dict(
                Counter(r["stats"]["reason"] for r in started if r["stats"]["verification"] == "rejected")
            ),
            "incomplete_reasons": dict(
                Counter(r["stats"]["reason"] for r in started if r["stats"]["verification"] == "incomplete")
            ),
        }

    not_started_reasons = dict(
        Counter(r["stats"]["reason"] for r in regular if r["stats"]["verification"] == "not_started")
    )

    return {
        "total_items": len(records),
        "evaluated_items": len(regular),
        "unsupported_items": len(unsupported),
        "unsupported_reasons": dict(Counter(r["stats"]["error"] for r in unsupported)),
        "core_counts": {
            "mate": core_counts["mate"],
            "nomate": core_counts["nomate"],
            "unknown": core_counts["unknown"],
        },
        "verified_counts": {
            "mate": verified_counts["mate"],
            "nomate": verified_counts["nomate"],
            "unknown": verified_counts["unknown"],
        },
        "solved_count": verified_counts["mate"] + verified_counts["nomate"],
        "contradictions": int(totals["contradictions"]),
        "totals": totals,
        "verification_by_claim": ver_by_claim,
        "not_started_reasons": not_started_reasons,
    }


def run_collection(args: argparse.Namespace) -> int:
    with args.positions.open("r", encoding="utf-8", newline="") as fh:
        rows = list(csv.DictReader(fh))

    comparison = None
    if args.comparison_csv and args.comparison_csv.exists():
        with args.comparison_csv.open("r", encoding="utf-8", newline="") as fh:
            comparison = {r["id"]: r for r in csv.DictReader(fh)}

    if args.dedup_only:
        if comparison is None:
            raise RuntimeError("--dedup-only requires --comparison-csv")
        rows = [r for r in rows if r["id"] in comparison]

    if args.nodes is not None and args.time_ms is not None:
        go_cmd = f"go mate {args.time_ms} nodes {args.nodes}"
    elif args.nodes is not None:
        go_cmd = f"go mate infinite nodes {args.nodes}"
    elif args.time_ms is not None:
        go_cmd = f"go mate {args.time_ms}"
    else:
        raise RuntimeError("either --nodes or --time-ms is required")

    core_list = [c.strip() for c in args.cores.split(",") if c.strip()]
    cores: queue.Queue[str] = queue.Queue()
    for c in core_list:
        cores.put(c)

    allow_two_royals = not args.two_royals_enabled

    def solve_one(row: dict) -> dict:
        core = cores.get()
        started = time.monotonic()
        try:
            eng = UsiEngine(args.engine, args.eval_file, args.hash_mib, core=core)
            try:
                rec = eng.run_position(
                    row["id"],
                    args.rules,
                    row["sfen"],
                    [],
                    go_cmd,
                    allow_two_royals=allow_two_royals,
                )
            finally:
                eng.close()
            rec["limit"] = int(row["limit"])
            rec["process_wall_us"] = int((time.monotonic() - started) * 1_000_000)
            st = rec["stats"]
            print(
                f"{rec['id']} core={st.get('core')} verified={st.get('verified')} "
                f"reason={st.get('reason')} visits={st.get('visits')} "
                f"solve_s={int(st.get('total_us', 0)) / 1e6:.3f}",
                flush=True,
            )
            return rec
        finally:
            cores.put(core)

    t_all = time.monotonic()
    with ThreadPoolExecutor(max_workers=len(core_list)) as pool:
        records = list(pool.map(solve_one, rows))
    wall_total_s = time.monotonic() - t_all

    has_reuses = any("reuses" in r["stats"] for r in records)
    csv_fields = [
        "id",
        "limit",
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
    ]
    if has_reuses:
        csv_fields.append("reuses")
    csv_fields += [
        "core_us",
        "verify_us",
        "research_us",
        "total_us",
        "mate_len",
        "go_wall_s",
        "process_wall_s",
        "moves",
    ]

    args.out_csv.parent.mkdir(parents=True, exist_ok=True)
    with args.out_csv.open("w", encoding="utf-8", newline="") as fh:
        writer = csv.DictWriter(fh, fieldnames=csv_fields)
        writer.writeheader()
        for r in records:
            st = r["stats"]
            row_out = {
                "id": r["id"],
                "limit": r["limit"],
                **{k: st[k] for k in csv_fields if k in st},
                "mate_len": r["mate_len"] if r["mate_len"] is not None else "",
                "go_wall_s": f"{r['wall_us'] / 1e6:.3f}",
                "process_wall_s": f"{r['process_wall_us'] / 1e6:.3f}",
                "moves": " ".join(r["moves"]),
            }
            writer.writerow(row_out)

    by_id = {r["id"]: r for r in records}
    summary_all = summarize_records(records)

    dedup_analysis = None
    if comparison is not None and all(pid in by_id for pid in comparison):
        mate_ids = [pid for pid, row in comparison.items() if row["noted_unsolvable"] == "False"]
        nomate_ids = [pid for pid, row in comparison.items() if row["noted_unsolvable"] == "True"]

        def timing_breakdown(pids: list[str], verdict: str) -> dict:
            times = sorted(
                int(by_id[i]["stats"]["total_us"]) / 1e6
                for i in pids
                if by_id[i]["stats"].get("verified") == verdict
            )
            return {
                "solved": len(times),
                "total": len(pids),
                "le_1s": sum(t <= 1.0 for t in times),
                "le_10s": sum(t <= 10.0 for t in times),
                "le_60s": sum(t <= 60.0 for t in times),
                "median_s": round(statistics.median(times), 3) if times else None,
                "max_s": round(max(times), 3) if times else None,
            }

        baseline_89 = [pid for pid in mate_ids if comparison[pid]["minase"] == "mate"]
        baseline_89_all_mate = all(by_id[pid]["stats"].get("verified") == "mate" for pid in baseline_89)
        baseline_89_missing = [pid for pid in baseline_89 if by_id[pid]["stats"].get("verified") != "mate"]
        baseline_89_visits = sum(int(by_id[pid]["stats"]["visits"]) for pid in baseline_89)
        baseline_89_solve_s = sum(int(by_id[pid]["stats"]["total_us"]) / 1e6 for pid in baseline_89)

        fmcs_conflicts = []
        for pid, ref in sorted(comparison.items()):
            fmcs_verdict = "mate" if ref["fmcs_255_found"] == "True" else ref["fmcs_255_outcome"]
            my_verdict = by_id[pid]["stats"].get("verified")
            if {my_verdict, fmcs_verdict} == {"mate", "nomate"}:
                fmcs_conflicts.append(
                    {"id": pid, "minase": my_verdict, "fmcs_255": fmcs_verdict}
                )

        unresolved_144 = [
            {
                "id": pid,
                "noted_unsolvable": comparison[pid]["noted_unsolvable"] == "True",
                "core": by_id[pid]["stats"].get("core"),
                "verification": by_id[pid]["stats"].get("verification"),
                "reason": by_id[pid]["stats"].get("reason"),
                "visits": by_id[pid]["stats"].get("visits"),
                "solve_s": round(int(by_id[pid]["stats"].get("total_us", 0)) / 1e6, 3),
            }
            for pid in sorted(comparison)
            if by_id[pid]["stats"].get("verified") == "unknown"
        ]

        special_ids = {}
        for pid in ("kh01", "kh18", "kh24", "kh60", "kh69", "sm06", "sm45", "sns19"):
            if pid in by_id:
                st = by_id[pid]["stats"]
                total_us = int(st.get("total_us", 0))
                special_ids[pid] = {
                    "core": st.get("core"),
                    "verified": st.get("verified"),
                    "verification": st.get("verification"),
                    "reason": st.get("reason"),
                    "visits": st.get("visits"),
                    "nodes": st.get("nodes"),
                    "verifier_positions": st.get("verifier_positions"),
                    "research_nodes": st.get("research_nodes"),
                    "researches": st.get("researches"),
                    "reuses": st.get("reuses"),
                    "solve_s": round(total_us / 1e6, 3),
                    "visits_per_sec": round(int(st.get("visits", 0)) * 1_000_000 / total_us, 1)
                    if total_us > 0
                    else 0.0,
                }

        dedup_analysis = {
            "dedup_count": len(comparison),
            "author_mate_122": timing_breakdown(mate_ids, "mate"),
            "author_nomate_22": timing_breakdown(nomate_ids, "nomate"),
            "baseline_89_check": {
                "baseline_count": len(baseline_89),
                "all_still_mate": baseline_89_all_mate,
                "missing_ids": baseline_89_missing,
                "visits_sum": baseline_89_visits,
                "baseline_visits_sum": 6_242_924,
                "within_baseline_visits": baseline_89_visits <= 6_242_924,
                "solve_seconds_sum": round(baseline_89_solve_s, 3),
            },
            "fmcs_255_mate_nomate_conflicts": fmcs_conflicts,
            "unresolved_144": unresolved_144,
            "notable_problems": special_ids,
        }

    prev_comparison = None
    if args.prev_json and args.prev_json.exists():
        prev_data = json.loads(args.prev_json.read_text(encoding="utf-8"))
        prev_by_id = {r["id"]: r for r in prev_data["records"]}
        prev_comparison = compare_with_previous(by_id, prev_by_id)

    out_payload = {
        "mode": "collection",
        "engine": str(args.engine),
        "eval_file": str(args.eval_file),
        "rules": args.rules,
        "hash_mib": args.hash_mib,
        "go_cmd": go_cmd,
        "cores": core_list,
        "wall_total_s": round(wall_total_s, 3),
        "summary": summary_all,
        "dedup_144": dedup_analysis,
        "previous_comparison": prev_comparison,
        "records": records,
    }
    args.out_json.parent.mkdir(parents=True, exist_ok=True)
    args.out_json.write_text(json.dumps(out_payload, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")

    if summary_all["contradictions"] != 0:
        print(f"ERROR: contradictions={summary_all['contradictions']}", file=sys.stderr)
        return 1
    if prev_comparison and prev_comparison["mate_nomate_flips_count"] != 0:
        print(f"ERROR: mate/nomate flips against previous: {prev_comparison['mate_nomate_flips']}", file=sys.stderr)
        return 1
    print(json.dumps(summary_all, ensure_ascii=False, indent=2))
    if dedup_analysis:
        print(json.dumps({k: v for k, v in dedup_analysis.items() if k != "unresolved_144"}, ensure_ascii=False, indent=2))
    if prev_comparison:
        print(json.dumps(prev_comparison, ensure_ascii=False, indent=2))
    return 0


def run_corpus(args: argparse.Namespace) -> int:
    loaded = json.loads(args.corpus.read_text(encoding="utf-8"))
    meta = loaded["meta"]
    corpus = loaded["positions"]
    go_cmd = f"go mate infinite nodes {args.nodes}"
    allow_two_royals = not args.two_royals_enabled

    expected_regressions = dict(MANDATORY_REGRESSIONS_BASE)
    if args.two_royals_enabled:
        expected_regressions["reg_07_defender_promotes_prince_two_royals"] = ("nomate", "passed", "none")

    hash_sizes = [int(h.strip()) for h in args.hash_mibs.split(",") if h.strip()]
    runs_by_hash: dict[str, dict] = {}

    for hash_mib in hash_sizes:
        eng = UsiEngine(args.engine, args.eval_file, hash_mib, core=args.core)
        try:
            records = []
            for item in corpus:
                rec = eng.run_position(
                    item["id"],
                    item["rules"],
                    item.get("sfen"),
                    item["moves"],
                    go_cmd,
                    allow_two_royals=allow_two_royals,
                )
                rec["category"] = item["category"]
                rec["offset"] = item.get("offset")
                rec["source"] = item["source"]
                records.append(rec)
        finally:
            eng.close()

        reg_failures = []
        by_id = {r["id"]: r for r in records}
        for reg_id, exp in expected_regressions.items():
            st = by_id[reg_id]["stats"]
            got = (st.get("verified"), st.get("verification"), st.get("reason"))
            if got != exp:
                reg_failures.append({"id": reg_id, "expected": exp, "got": got})

        by_group = defaultdict(list)
        for r in records:
            key = f"{r['category']}:end-{r['offset']}" if r.get("offset") else r["category"]
            by_group[key].append(r)
        groups_summary = {}
        for k, items in sorted(by_group.items()):
            vc = Counter(r["stats"].get("verified") for r in items)
            groups_summary[k] = {
                "count": len(items),
                "mate": vc["mate"],
                "nomate": vc["nomate"],
                "unknown": vc["unknown"],
            }

        summary = summarize_records(records)
        summary["by_group"] = groups_summary
        runs_by_hash[str(hash_mib)] = {
            "hash_mib": hash_mib,
            "mandatory_regression_failures": reg_failures,
            "summary": summary,
            "records": records,
        }
        if args.out_csv_prefix is not None:
            has_reuses = any("reuses" in r["stats"] for r in records)
            csv_fields = [
                "id",
                "category",
                "offset",
                "rules",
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
            ]
            if has_reuses:
                csv_fields.append("reuses")
            csv_fields += [
                "core_us",
                "verify_us",
                "research_us",
                "total_us",
                "mate_len",
                "moves",
            ]
            csv_path = Path(f"{args.out_csv_prefix}-{hash_mib}mib.csv")
            csv_path.parent.mkdir(parents=True, exist_ok=True)
            with csv_path.open("w", encoding="utf-8", newline="") as fh:
                writer = csv.DictWriter(fh, fieldnames=csv_fields)
                writer.writeheader()
                for r in records:
                    st = r["stats"]
                    writer.writerow(
                        {
                            "id": r["id"],
                            "category": r["category"],
                            "offset": r["offset"] if r["offset"] is not None else "",
                            "rules": r["rules"],
                            **{k: st[k] for k in csv_fields if k in st},
                            "mate_len": r["mate_len"] if r["mate_len"] is not None else "",
                            "moves": " ".join(r["moves"]),
                        }
                    )


    flips_between_hashes = []
    if len(hash_sizes) >= 2:
        primary_key = str(hash_sizes[0])
        primary_by_id = {r["id"]: r for r in runs_by_hash[primary_key]["records"]}
        for secondary_mib in hash_sizes[1:]:
            sec_key = str(secondary_mib)
            for r2 in runs_by_hash[sec_key]["records"]:
                r1 = primary_by_id[r2["id"]]
                v1 = r1["stats"].get("verified")
                v2 = r2["stats"].get("verified")
                if {v1, v2} == {"mate", "nomate"}:
                    flips_between_hashes.append(
                        {"id": r1["id"], primary_key: v1, sec_key: v2}
                    )

    prev_comparisons = {}
    if args.prev_json and args.prev_json.exists():
        prev_data = json.loads(args.prev_json.read_text(encoding="utf-8"))
        for h_key, run_data in runs_by_hash.items():
            if h_key in prev_data.get("runs_by_hash", {}):
                curr_by_id = {r["id"]: r for r in run_data["records"]}
                prev_by_id = {r["id"]: r for r in prev_data["runs_by_hash"][h_key]["records"]}
                prev_comparisons[h_key] = compare_with_previous(curr_by_id, prev_by_id)

    payload = {
        "mode": "corpus",
        "engine": str(args.engine),
        "eval_file": str(args.eval_file),
        "nodes_budget": args.nodes,
        "two_royals_enabled": args.two_royals_enabled,
        "corpus_meta": meta,
        "hash_mibs": hash_sizes,
        "flips_between_hashes": flips_between_hashes,
        "previous_comparisons": prev_comparisons,
        "runs_by_hash": runs_by_hash,
    }
    args.out_json.parent.mkdir(parents=True, exist_ok=True)
    args.out_json.write_text(json.dumps(payload, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")

    exit_code = 0
    for h_key, run_data in runs_by_hash.items():
        if run_data["mandatory_regression_failures"]:
            print(
                f"ERROR: mandatory regression failures ({h_key} MiB): {run_data['mandatory_regression_failures']}",
                file=sys.stderr,
            )
            exit_code = 1
        if run_data["summary"]["contradictions"] != 0:
            print(
                f"ERROR: contradictions ({h_key} MiB)={run_data['summary']['contradictions']}",
                file=sys.stderr,
            )
            exit_code = 1
        print(f"=== Hash {h_key} MiB ===")
        print(json.dumps(run_data["summary"], ensure_ascii=False, indent=2))

    if flips_between_hashes:
        print(f"ERROR: flips between TT sizes: {flips_between_hashes}", file=sys.stderr)
        exit_code = 1

    for h_key, cmp_res in prev_comparisons.items():
        print(f"=== Comparison vs previous ({h_key} MiB) ===")
        print(json.dumps(cmp_res, ensure_ascii=False, indent=2))
        if cmp_res["mate_nomate_flips_count"] != 0:
            print(f"ERROR: mate/nomate flips vs previous ({h_key} MiB)", file=sys.stderr)
            exit_code = 1

    return exit_code


def main() -> int:
    ap = argparse.ArgumentParser()
    sub = ap.add_subparsers(dest="cmd", required=True)

    p_col = sub.add_parser("collection", help="Run Condition A, B, or D on positions.csv")
    p_col.add_argument("--engine", type=Path, required=True)
    p_col.add_argument("--eval-file", type=Path, required=True)
    p_col.add_argument("--positions", type=Path, required=True)
    p_col.add_argument("--comparison-csv", type=Path, default=None)
    p_col.add_argument("--dedup-only", action="store_true")
    p_col.add_argument("--rules", default="JCSA")
    p_col.add_argument("--hash-mib", type=int, required=True)
    p_col.add_argument("--nodes", type=int, default=None)
    p_col.add_argument("--time-ms", type=int, default=None)
    p_col.add_argument("--cores", default="0,1,2,3,4,5,6,7")
    p_col.add_argument("--two-royals-enabled", action="store_true")
    p_col.add_argument("--prev-json", type=Path, default=None)
    p_col.add_argument("--out-csv", type=Path, required=True)
    p_col.add_argument("--out-json", type=Path, required=True)

    p_cor = sub.add_parser("corpus", help="Run Condition C on corpus.json across TT capacities")
    p_cor.add_argument("--engine", type=Path, required=True)
    p_cor.add_argument("--eval-file", type=Path, required=True)
    p_cor.add_argument("--corpus", type=Path, required=True)
    p_cor.add_argument("--nodes", type=int, default=200_000)
    p_cor.add_argument("--hash-mibs", default="256,16")
    p_cor.add_argument("--core", default=None)
    p_cor.add_argument("--two-royals-enabled", action="store_true")
    p_cor.add_argument("--prev-json", type=Path, default=None)
    p_cor.add_argument("--out-json", type=Path, required=True)
    p_cor.add_argument("--out-csv-prefix", type=Path, default=None)

    args = ap.parse_args()
    if args.cmd == "collection":
        return run_collection(args)
    return run_corpus(args)


if __name__ == "__main__":
    raise SystemExit(main())
