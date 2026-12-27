#!/usr/bin/env python3
"""無人改善ループ（終了時の確認と振り返り生成）の公開契約と判断境界を検証する。

根拠:
- docs/plans/unattended-improvement-loop.md（「ループの実行の進行」「終了時の確認」「振り返りを仕組みへ戻す手順」）
- docs/measurements/adhoc/hachu-v320-benchmark.md（1/64時間ハンデ対局の規則・持ち時間・ペア数・所要時間）
- crates/minase/src/bin/minase/match_runner/storage.rs, crates/minase/src/harness/player.rs,
  crates/minase/src/harness/engine/probe.rs（実ハーネスのRunManifestおよびRunSummaryのJSON形式）
"""

from __future__ import annotations

import copy
from datetime import datetime, timedelta, timezone
import hashlib
import json
import os
from pathlib import Path
import re
import shutil
import sys
import tempfile
import unittest
from unittest import mock

REPO_ROOT = Path(__file__).resolve().parents[2]
if str(REPO_ROOT) not in sys.path:
    sys.path.insert(0, str(REPO_ROOT))

from scripts.loop import kinds, ledger, retrospective, runner
from scripts.loop.test_loop_phase1 import _git, _init_git_repo
from scripts.loop.test_loop_phase3 import _commit_file


def make_real_hachu_manifest(
    *,
    seed: int,
    cand_commit: str,
    eval_file: str,
    eval_sha: str,
    hachu_bin: str,
    threads: int = 1,
    hash_mb: int = 256,
) -> dict:
    """Rustのmatch_runnerが実際に出力するElo+CECPのRunManifest(format_version=8)を返す。"""
    return {
        "format_version": 8,
        "ponder": False,
        "seed": seed,
        "rules_source": "L1,L3,P0,P5,P6,R2,E1,E2",
        "canonical_rules": ["L1", "L3", "P0", "P5", "P6", "R2", "E1", "E2"],
        "max_ply": 4096,
        "response_timeout_secs": 120,
        "mode": {"kind": "elo"},
        "candidate": {
            "identity": {
                "kind": "commit",
                "hash": cand_commit,
                "sha256": "c" * 64,
                "args": [],
                "working_directory": "/tmp",
            },
            "limit": {"kind": "time", "base_ms": 937, "increment_ms": 16, "byoyomi_ms": 0},
            "options": [["EvalFile", eval_file]],
            "network_sha256": eval_sha,
        },
        "baseline": {
            "identity": {
                "kind": "command",
                "program": hachu_bin,
                "args": [],
                "protocol": "cecp",
                "working_directory": "/tmp",
            },
            "limit": {"kind": "time", "base_ms": 60000, "increment_ms": 1000, "byoyomi_ms": 0},
            "options": [],
            "network_sha256": None,
        },
        "engine_threads": {"candidate": threads, "baseline": None},
        "hash_mb": {"candidate": hash_mb, "baseline": hash_mb},
        "concurrency": 17,
    }


def write_elo_match_dir(
    run_dir: Path,
    *,
    seed: int,
    cand_commit: str,
    hachu_bin: str,
    eval_sha: str,
    eval_file: str = "/nets/eval.bin",
    pentanomial: tuple[int, int, int, int, int] = (15, 0, 54, 0, 31),
    discarded_pairs: int = 0,
    hachu_illegal_moves: int = 0,
    cand_rejected_moves: int = 0,
    hachu_rejected_moves: int = 0,
    interrupted: bool = False,
    invocation_active: bool = False,
    target_pairs: int | None = None,
    manifest_override: dict | None = None,
) -> None:
    """実ハーネスと同じRunManifest/RunSummary形式でHaChu 1/64時間ハンデ対局の記録ディレクトリを作る。"""
    pairs_dir = run_dir / "pairs"
    pairs_dir.mkdir(parents=True, exist_ok=True)
    total_pairs = sum(pentanomial) + discarded_pairs
    target = total_pairs if target_pairs is None else target_pairs
    manifest = manifest_override or make_real_hachu_manifest(
        seed=seed,
        cand_commit=cand_commit,
        eval_file=eval_file,
        eval_sha=eval_sha,
        hachu_bin=hachu_bin,
    )
    (run_dir / "manifest.json").write_text(json.dumps(manifest) + "\n", encoding="utf-8")
    (run_dir / "invocations.json").write_text(
        json.dumps([{"target_pairs": target}]) + "\n",
        encoding="utf-8",
    )
    (run_dir / "summary.json").write_text(
        json.dumps(
            {
                "active_wall_time_ns": 3_000_000_000_000,
                "interrupted": interrupted,
                "invocation_active": invocation_active,
            }
        )
        + "\n",
        encoding="utf-8",
    )

    categories: list[int | None] = []
    for cat, count in enumerate(pentanomial):
        categories.extend([cat] * count)
    categories.extend([None] * discarded_pairs)

    rem_hachu_illegal = hachu_illegal_moves
    rem_cand_rejected = cand_rejected_moves
    rem_hachu_rejected = hachu_rejected_moves

    for idx, cat in enumerate(categories, 1):
        games = []
        for g_idx, cand_color in enumerate(("black", "white")):
            base_color = "white" if cand_color == "black" else "black"
            if cat is None:
                term = {"kind": "cutoff"}
            elif g_idx == 0 and rem_hachu_illegal > 0:
                rem_hachu_illegal -= 1
                term = {"kind": "forfeit", "loser": base_color, "reason": "illegal_move"}
            elif g_idx == 0 and rem_hachu_rejected > 0:
                rem_hachu_rejected -= 1
                term = {"kind": "forfeit", "loser": base_color, "reason": "rejected_move"}
            elif g_idx == 1 and rem_cand_rejected > 0:
                rem_cand_rejected -= 1
                term = {"kind": "forfeit", "loser": cand_color, "reason": "rejected_move"}
            else:
                winner = cand_color if (cat or 0) >= 2 else base_color
                term = {"kind": "adjudicated_win", "winner": winner, "reason": "RoyalExtinction"}
            games.append(
                {
                    "candidate_color": cand_color,
                    "candidate_cpu_time_ns": 1_000_000,
                    "baseline_cpu_time_ns": 1_000_000,
                    "candidate_peak_rss_bytes": 10_000_000,
                    "baseline_peak_rss_bytes": 10_000_000,
                    "turns": [],
                    "termination": term,
                }
            )
        pair = {
            "pair_number": idx,
            "pair_seed": seed + idx,
            "opening": {"seed": seed + idx, "moves": []},
            "category": cat,
            "games": games,
        }
        (pairs_dir / f"{idx:020d}.json").write_text(json.dumps(pair) + "\n", encoding="utf-8")


class EndOfRunEstimateTests(unittest.TestCase):
    def test_estimate_end_of_run_hours_boundaries(self):
        hachu_hours = retrospective.HACHU_AUDIT_ESTIMATED_HOURS
        both_hours = retrospective.OVERALL_LTC_ESTIMATED_HOURS + hachu_hours
        self.assertEqual(
            tuple(map(retrospective.estimate_end_of_run_hours, (0, 1, 2, 5))),
            (0.0, hachu_hours, both_hours, both_hours),
        )


class BranchCommitVerificationAndAdoptionCountTests(unittest.TestCase):
    def setUp(self):
        self._tmp = tempfile.TemporaryDirectory(prefix="minase-loop-retro-commits-")
        self.addCleanup(self._tmp.cleanup)
        self.root = Path(self._tmp.name)
        self.repo, self.start_commit = _init_git_repo(self.root / "ws")

    def test_verify_loop_branch_commits_handles_out_of_order_registration_stacked_adoptions_and_drift(self):
        c1 = _commit_file(
            self.repo, self.start_commit, "crates/minase/src/search/alphabeta/search.rs", "pub fn f() {}\n", "feat: p2"
        )
        s1 = _commit_file(
            self.repo, c1, "crates/minase/src/search/alphabeta/search.rs", "pub fn f() { let _ = 1; }\n", "perf: s1"
        )
        s2 = _commit_file(
            self.repo, s1, "crates/minase/src/search/alphabeta/search.rs", "pub fn f() { let _ = 2; }\n", "perf: s2"
        )
        c_final = _commit_file(
            self.repo, s2, "crates/minase/src/search/alphabeta/search.rs", "pub fn f() { let _ = 9; }\n", "feat: p1-rebased"
        )
        _git(self.repo, "branch", "loop/r1", c_final)

        run_ledger = ledger.RunLedger(self.root / "ledger.jsonl")
        # Register p0001 BEFORE p0002, but adopt p0002 FIRST, then speed stack p0005, and adopt p0001 LAST!
        run_ledger.append(
            {
                "event_type": "proposal_registered",
                "proposal_id": "p0001",
                "parent_proposal_id": None,
                "kind": "strength",
                "perspective": "1",
                "claim": "adopted last despite earlier ID",
                "diagnosis": {"condition": "stc", "observed": "10", "reason": "ok"},
                "baseline_commit": s2,
                "proposal_commit": c_final,
            }
        )
        run_ledger.append(
            {
                "event_type": "proposal_registered",
                "proposal_id": "p0002",
                "parent_proposal_id": None,
                "kind": "strength",
                "perspective": "2",
                "claim": "adopted first",
                "diagnosis": {"condition": "stc", "observed": "10", "reason": "ok"},
                "baseline_commit": self.start_commit,
                "proposal_commit": c1,
            }
        )
        run_ledger.append({"event_type": "branch_advanced", "proposal_id": "p0002", "stacked": False})
        for pid, parent_c, cur_c in (("p0003", c1, s1), ("p0004", s1, s2)):
            run_ledger.append(
                {
                    "event_type": "proposal_registered",
                    "proposal_id": pid,
                    "parent_proposal_id": None,
                    "kind": "speed",
                    "perspective": "3",
                    "claim": pid,
                    "diagnosis": {"condition": "bench", "observed": "+2%", "reason": "ok"},
                    "baseline_commit": parent_c,
                    "proposal_commit": cur_c,
                }
            )
            run_ledger.append({"event_type": "branch_advanced", "proposal_id": pid, "stacked": True})
        run_ledger.append(
            {
                "event_type": "proposal_registered",
                "proposal_id": "p0005",
                "parent_proposal_id": None,
                "kind": "speed",
                "perspective": "stacked_gate",
                "claim": "speed stack gate",
                "diagnosis": {"condition": "bench", "observed": "1.04", "reason": "ok"},
                "baseline_commit": c1,
                "proposal_commit": s2,
                "constituent_commits": [s1, s2],
            }
        )
        run_ledger.append(
            {
                "event_type": "branch_advanced",
                "proposal_id": "p0005",
                "stacked": False,
                "constituent_commits": [s1, s2],
            }
        )
        run_ledger.append({"event_type": "branch_advanced", "proposal_id": "p0001", "stacked": False})

        state = run_ledger.derive_state()
        self.assertEqual(retrospective.count_loop_adoptions(state), 3)
        ok, reason = retrospective.verify_loop_branch_commits(
            self.repo, start_commit=self.start_commit, loop_branch_ref="refs/heads/loop/r1", state=state
        )
        self.assertTrue(ok, reason)

        # Extra unrecorded commit on loop/r1 fails verification
        extra = _commit_file(
            self.repo, c_final, "crates/minase/src/search/alphabeta/search.rs", "pub fn f() { let _ = 3; }\n", "feat: rogue"
        )
        _git(self.repo, "update-ref", "refs/heads/loop/r1", extra)
        ok_extra, reason_extra = retrospective.verify_loop_branch_commits(
            self.repo, start_commit=self.start_commit, loop_branch_ref="refs/heads/loop/r1", state=state
        )
        self.assertFalse(ok_extra)
        self.assertIsNotNone(reason_extra)

        # Missing adopted commit on loop/r1 (pointing at s2 instead of c_final) fails verification
        _git(self.repo, "update-ref", "refs/heads/loop/r1", s2)
        ok_missing, reason_missing = retrospective.verify_loop_branch_commits(
            self.repo, start_commit=self.start_commit, loop_branch_ref="refs/heads/loop/r1", state=state
        )
        self.assertFalse(ok_missing)
        self.assertIsNotNone(reason_missing)

        # Broken baseline_commit chain even when git branch commits match [c1] fails verification
        _git(self.repo, "branch", "loop/r_bad_chain", c1)
        bad_chain_ledger = ledger.RunLedger(self.root / "bad-chain.jsonl")
        bad_chain_ledger.append(
            {
                "event_type": "proposal_registered",
                "proposal_id": "p0001",
                "parent_proposal_id": None,
                "kind": "strength",
                "perspective": "1",
                "claim": "mismatched baseline_commit",
                "diagnosis": {"condition": "stc", "observed": "10", "reason": "ok"},
                "baseline_commit": c_final,
                "proposal_commit": c1,
            }
        )
        bad_chain_ledger.append({"event_type": "branch_advanced", "proposal_id": "p0001", "stacked": False})
        ok_chain, reason_chain = retrospective.verify_loop_branch_commits(
            self.repo,
            start_commit=self.start_commit,
            loop_branch_ref="refs/heads/loop/r_bad_chain",
            state=bad_chain_ledger.derive_state(),
        )
        self.assertFalse(ok_chain)
        self.assertIsNotNone(reason_chain)


class HaChuCommandAndInspectionTests(unittest.TestCase):
    def test_hachu_command_uses_handicap_conditions_for_fixed_pairs(self):
        cmd = retrospective.build_hachu_handicap_command(
            harness=Path("/data/loop/r1/bin/minase"),
            run_dir=Path("/data/loop/r1/matches/audit-hachu-head"),
            seed=5_000_000,
            candidate_commit="a" * 40,
            eval_file=Path("/nets/eval.bin"),
            hachu_bin="/usr/games/hachu",
            concurrency=17,
            hash_mb=256,
        )
        self.assertEqual(
            cmd,
            [
                "compute",
                "/data/loop/r1/bin/minase",
                "match",
                "run",
                "--run-dir",
                "/data/loop/r1/matches/audit-hachu-head",
                "--seed",
                "5000000",
                "--candidate",
                f"commit:{'a' * 40}",
                "--candidate-option",
                "EvalFile=/nets/eval.bin",
                "--candidate-limit",
                "time=937+16",
                "--baseline",
                "cecp:/usr/games/hachu",
                "--baseline-limit",
                "time=60000+1000",
                "--rules",
                "L1,L3,P0,P5,P6,R2,E1,E2",
                "--candidate-hash",
                "256",
                "--baseline-hash",
                "256",
                "--concurrency",
                "17",
                "--max-ply",
                "4096",
                "--response-timeout",
                "120",
                "elo",
                "--pairs",
                "100",
            ],
        )

    def test_hachu_inspection_requires_complete_pairs_and_reports_discarded_pairs(self):
        with tempfile.TemporaryDirectory() as tmp:
            # 1. Real Rust harness manifest (mode={"kind": "elo"}, baseline.identity.kind="command" + protocol="cecp",
            #    engine_threads={"candidate": 1, "baseline": None}) AND resumed run (interrupted=True, invocation_active=False)
            #    MUST succeed!
            m_dir = Path(tmp) / "hachu-resumed-ok"
            write_elo_match_dir(
                m_dir,
                seed=5_000_000,
                cand_commit="a" * 40,
                hachu_bin="/usr/games/hachu",
                eval_sha="e" * 64,
                eval_file="/nets/eval.bin",
                pentanomial=(15, 0, 52, 0, 31),
                discarded_pairs=2,
                hachu_illegal_moves=3,
                cand_rejected_moves=1,
                hachu_rejected_moves=2,
                interrupted=True,
                invocation_active=False,
            )
            expectations = dict(
                expected_seed=5_000_000, expected_candidate_commit="a" * 40, expected_eval_sha256="e" * 64,
                expected_eval_file=Path("/nets/eval.bin"), expected_hachu_bin="/usr/games/hachu",
                expected_threads=1, expected_hash_mb=256,
            )
            summary = retrospective.inspect_hachu_benchmark(m_dir, **expectations)
            self.assertEqual(summary.completed_pairs, 100)
            self.assertEqual(summary.valid_pairs, 98)
            self.assertEqual(summary.discarded_pairs, 2)
            self.assertEqual(summary.pentanomial, (15, 0, 52, 0, 31))
            self.assertIsNotNone(summary.score_rate)
            self.assertAlmostEqual(summary.score_rate or 0.0, (2 * 52 + 4 * 31) / (4 * 98))
            self.assertEqual(summary.hachu_illegal_moves, 3)
            self.assertEqual(summary.hachu_rejected_moves, 2)
            self.assertEqual(summary.candidate_rejected_moves, 1)

            for field, mismatch in (
                ("expected_seed", 5_000_001),
                ("expected_candidate_commit", "b" * 40),
                ("expected_eval_sha256", "f" * 64),
                ("expected_hachu_bin", "/usr/games/other"),
                ("expected_eval_file", Path("/nets/other.bin")),
                ("expected_threads", 4),
                ("expected_hash_mb", 64),
            ):
                with self.subTest(mismatched=field):
                    with self.assertRaises(ValueError):
                        retrospective.inspect_hachu_benchmark(m_dir, **{**expectations, field: mismatch})

            # 2. All 100 pairs discarded -> score_rate must be None (not 0.0!), and markdown notes score unavailable
            m_all_disc = Path(tmp) / "hachu-all-discarded"
            write_elo_match_dir(
                m_all_disc,
                seed=5_000_000,
                cand_commit="a" * 40,
                hachu_bin="/usr/games/hachu",
                eval_sha="e" * 64,
                eval_file="/nets/eval.bin",
                pentanomial=(0, 0, 0, 0, 0),
                discarded_pairs=100,
            )
            sum_disc = retrospective.inspect_hachu_benchmark(
                m_all_disc,
                expected_seed=5_000_000,
                expected_candidate_commit="a" * 40,
                expected_eval_sha256="e" * 64,
                expected_eval_file=Path("/nets/eval.bin"),
                expected_hachu_bin="/usr/games/hachu",
                expected_threads=1,
                expected_hash_mb=256,
            )
            self.assertEqual(sum_disc.valid_pairs, 0)
            self.assertIsNone(sum_disc.score_rate)
            rendered = retrospective.render_hachu_markdown("audit-hachu-head", "a" * 40, 5_000_000, sum_disc)
            self.assertIn("算出不可", rendered)
            self.assertNotIn("0.0%", rendered)

            # 3. invocation_active=True (still running / unresumed crash) or < 100 pairs MUST raise ValueError
            m_active = Path(tmp) / "hachu-active"
            write_elo_match_dir(
                m_active,
                seed=5_000_000,
                cand_commit="a" * 40,
                hachu_bin="/usr/games/hachu",
                eval_sha="e" * 64,
                eval_file="/nets/eval.bin",
                invocation_active=True,
            )
            with self.assertRaises(ValueError):
                retrospective.inspect_hachu_benchmark(
                    m_active,
                    expected_seed=5_000_000,
                    expected_candidate_commit="a" * 40,
                    expected_eval_sha256="e" * 64,
                )

            m_short = Path(tmp) / "hachu-short"
            write_elo_match_dir(
                m_short, seed=5_000_000, cand_commit="a" * 40, hachu_bin="/usr/games/hachu",
                eval_sha="e" * 64, eval_file="/nets/eval.bin", pentanomial=(0, 0, 99, 0, 0),
            )
            with self.assertRaises(ValueError):
                retrospective.inspect_hachu_benchmark(
                    m_short, expected_seed=5_000_000, expected_candidate_commit="a" * 40,
                    expected_eval_sha256="e" * 64,
                )

    def test_hachu_manifest_rejects_mismatched_conditions_and_identities(self):
        base_manifest = make_real_hachu_manifest(
            seed=5_000_000, cand_commit="a" * 40, eval_file="/nets/eval.bin",
            eval_sha="e" * 64, hachu_bin="/usr/games/hachu",
        )
        expectations = {"expected_eval_file": Path("/nets/eval.bin"),
                        "expected_hachu_bin": "/usr/games/hachu", "expected_threads": 1}
        retrospective.check_hachu_manifest(base_manifest, 5_000_000, "a" * 40, "e" * 64, 256, **expectations)
        for label, mutate in (
            ("bad_mode", lambda m: m.__setitem__("mode", {"kind": "gsprt"})),
            ("extra_mode_pairs", lambda m: m.__setitem__("mode", {"kind": "elo", "pairs": 100})),
            ("bad_seed", lambda m: m.__setitem__("seed", 5_000_001)),
            ("bad_rules", lambda m: m.__setitem__("rules_source", "JCSA")),
            ("bad_ponder", lambda m: m.__setitem__("ponder", True)),
            ("bad_max_ply", lambda m: m.__setitem__("max_ply", 512)),
            ("bad_timeout", lambda m: m.__setitem__("response_timeout_secs", 30)),
            ("bad_cand_commit", lambda m: m["candidate"]["identity"].__setitem__("hash", "b" * 40)),
            ("bad_eval_sha", lambda m: m["candidate"].__setitem__("network_sha256", "f" * 64)),
            ("bad_eval_opt", lambda m: m["candidate"].__setitem__("options", [["EvalFile", "/other.bin"]])),
            ("bad_cand_limit", lambda m: m["candidate"]["limit"].__setitem__("base_ms", 60000)),
            ("bad_base_limit", lambda m: m["baseline"]["limit"].__setitem__("base_ms", 937)),
            ("bad_base_protocol", lambda m: m["baseline"]["identity"].__setitem__("protocol", "usi")),
            ("bad_base_program", lambda m: m["baseline"]["identity"].__setitem__("program", "/usr/games/other")),
            ("bad_threads", lambda m: m["engine_threads"].__setitem__("candidate", 4)),
            ("bad_hash", lambda m: m["hash_mb"].__setitem__("baseline", 64)),
        ):
            with self.subTest(mutation=label):
                bad = copy.deepcopy(base_manifest)
                mutate(bad)
                with self.assertRaises(ValueError):
                    retrospective.check_hachu_manifest(bad, 5_000_000, "a" * 40, "e" * 64, 256, **expectations)


class RetrospectiveRendererUnitTests(unittest.TestCase):
    def test_renderer_preserves_identifiers_excludes_ranked_training_from_table1_and_handles_missing_session_cost(self):
        with tempfile.TemporaryDirectory() as tmp:
            rl = ledger.RunLedger(Path(tmp) / "ledger.jsonl")
            rl.append(
                {
                    "event_type": "proposal_registered",
                    "proposal_id": "p0001",
                    "parent_proposal_id": None,
                    "kind": "strength",
                    "perspective": "該当なし",
                    "claim": "keep identifier run-2026-12-24 and pipe | newline\nsafe",
                    "diagnosis": {"condition": "stc", "observed": "10", "reason": "ok"},
                    "baseline_commit": "0" * 40,
                    "proposal_commit": "1" * 40,
                }
            )
            rl.append({"event_type": "branch_advanced", "proposal_id": "p0001", "stacked": False})
            # Injected session_runner exhausted event without cost_usd
            rl.append({"event_type": "session_finished", "kind": "strength", "outcome": "exhausted"})
            rl.append({"event_type": "session_finished", "kind": "training", "outcome": "submit", "cost_usd": 0.75})
            # Ranked training branches (including perspective "該当なし") and controls
            for bid, persp, claim, verdict, ranking in (
                ("control-1", "control", "control 1", "screened", None),
                ("control-2", "control", "control 2", "screened", None),
                (
                    "b0001",
                    "該当なし",
                    "cosine lr training branch",
                    "ranked",
                    {"comparison": {
                        "valid_both": {"mean": 0.085, "lower": 0.025, "upper": 0.145},
                        "discarded_as_losses": {"mean": -0.03, "lower": -0.08, "upper": 0.02},
                        "discarded_as_wins": {"mean": 0.12, "lower": 0.09, "upper": 0.19},
                    }},
                ),
            ):
                rl.append(
                    {
                        "event_type": "training_branch_registered",
                        "branch_id": bid,
                        "settings": {"lr_schedule": "cosine"},
                        "generation_seed_offset": 1000,
                        "train_seed_base": 2000,
                        "perspective": persp,
                        "claim": claim,
                        "diagnosis": {"condition": "c100", "observed": "0.5", "reason": "test"},
                    }
                )
                rl.append(
                    {
                        "event_type": "training_branch_updated",
                        "branch_id": bid,
                        "verdict": verdict,
                        "screening": {"score_rate": 0.52 if bid == "control-1" else 0.54},
                        "ranking": ranking,
                    }
                )

            state = rl.derive_state()
            events = rl.read_events()
            kind_defs = {k.name: k for k in kinds.load_kinds_dir(REPO_ROOT / "scripts/loop/kinds")}
            config = {
                "name": "run-2026-12-24",
                "deadline": "2026-12-30T10:00:00+00:00",
                "workstation_budget_hours": 20.0,
                "kind_limits": {"strength": 10.0},
                "vast_budget_usd": 0.0,
                "session_budget_usd": 5.0,
                "session_max_time_seconds": 1800,
                "session_max_cost_usd": 2.0,
                "start_commit": "0" * 40,
            }
            md = retrospective.render_retrospective_markdown(
                name="run-2026-12-24",
                config=config,
                head="1" * 40,
                state=state,
                events=events,
                kind_defs=kind_defs,
                checks=["audit-hachu-start: 100ペア完了。"],
                via_finish=False,
                vast_spent=0.0,
                vast_checked=False,
            )
            for text in (
                "両方が有効なペア: ペア平均 +8.50 ポイント（95%信頼区間 +2.50 ～ +14.50 ポイント）",
                "片側破棄を負けと仮定: ペア平均 -3.00 ポイント（95%信頼区間 -8.00 ～ +2.00 ポイント）",
                "片側破棄を勝ちと仮定: ペア平均 +12.00 ポイント（95%信頼区間 +9.00 ～ +19.00 ポイント）",
            ):
                with self.subTest(interval=text):
                    self.assertIn(text, md)
            # Identifier `run-2026-12-24` MUST NOT be rewritten into `run-2026年12月24日`!
            self.assertIn("run-2026-12-24", md)
            self.assertNotIn("run-2026年12月24日", md)
            self.assertNotIn("—", md)
            self.assertNotIn("―", md)

            # Ranked training branch b0001 MUST appear in 学習分岐 section, NOT in Table 1 (`観点が該当なしだった採用項目` / `採用案`)!
            t1_start = md.index("## 観点が該当なしだった採用")
            t2_start = md.index("## 暫定値と実行記録")
            table1_block = md[t1_start:t2_start]
            self.assertIn("p0001", table1_block)
            self.assertNotIn("cosine lr training branch", table1_block)
            self.assertIn("cosine lr training branch", md)
            self.assertIn("keep identifier run-2026-12-24 and pipe &#124; newline safe", table1_block)
            self.assertIn("0.75 米ドルを使った", md)
            training_row = [line for line in md.splitlines() if line.startswith("| b0001 |")]
            self.assertEqual(len(training_row), 1, training_row)
            self.assertIn("+8.50", training_row[0])
            self.assertIn("+2.50 ～ +14.50", training_row[0])
            control_difference = [
                line for line in md.splitlines()
                if "予備測定" in line and "control-1" in line and "control-2" in line and "ポイント" in line
            ]
            self.assertEqual(len(control_difference), 1, control_difference)
            self.assertEqual(re.findall(r"control-[12]", control_difference[0]), ["control-2", "control-1"])
            points = re.findall(r"[+-]\d+(?:\.\d+)?(?=\s*ポイント)", control_difference[0])
            self.assertEqual(len(points), 1, control_difference)
            self.assertAlmostEqual(float(points[0]), 2.0)


class RetrospectiveTablesAndEndOfRunIntegrationTests(unittest.TestCase):
    def setUp(self):
        self._tmp = tempfile.TemporaryDirectory(prefix="minase-loop-retro-e2e-")
        self.addCleanup(self._tmp.cleanup)
        self.root = Path(self._tmp.name)

    def _build_loop_runner(
        self,
        name: str,
        *,
        deadline: str = "2099-01-01T00:00:00+00:00",
        workstation_budget_hours: float = 50.0,
        vast_budget_usd: float = 0.0,
        state_file: Path | None = None,
    ) -> tuple[runner.LoopRunner, Path, str, Path]:
        ws = self.root / name
        repo, start_commit = _init_git_repo(ws)
        data_loop = self.root / f"data-loop-{name}"
        run_dir = data_loop / name
        (run_dir / "kinds").mkdir(parents=True)
        for toml_file in (REPO_ROOT / "scripts/loop/kinds").glob("*.toml"):
            (run_dir / "kinds" / toml_file.name).write_text(toml_file.read_text(encoding="utf-8"), encoding="utf-8")
        shutil.copyfile(REPO_ROOT / "scripts/loop/perspectives.md", run_dir / "perspectives.md")
        eval_file = ws / "eval.bin"
        eval_file.write_bytes(b"fixed-eval-weights")
        eval_sha = hashlib.sha256(eval_file.read_bytes()).hexdigest()

        hachu_bin = ws / "fake-hachu"
        hachu_bin.write_text("#!/bin/sh\nexit 0\n", encoding="utf-8")
        hachu_bin.chmod(0o755)

        if state_file is None:
            state_file = ws / "minase_state.json"
        state_file.write_text(
            json.dumps(
                {
                    "calls": [],
                    "create_stop_on_first_ltc": False,
                    "create_stop_on_first_hachu": False,
                    "pause_on_ltc_until_interrupted": False,
                }
            ),
            encoding="utf-8",
        )
        stop_path = run_dir / "STOP"

        minase_bin = run_dir / "bin/minase"
        minase_bin.parent.mkdir(parents=True)
        # Fake minase matching REAL Rust RunManifest & RunSummary semantics:
        # - Elo mode writes mode={"kind": "elo"}, baseline.identity.kind="command" + protocol="cecp", engine_threads.baseline=None.
        # - Interrupted invocations leave invocation_active=True, and --resume writes interrupted=True, invocation_active=False!
        minase_bin.write_text(
            f"#!{sys.executable}\n"
            "import json, os, pathlib, signal, sys\n"
            f"st_path = pathlib.Path({str(state_file)!r})\n"
            f"stop_path = pathlib.Path({str(stop_path)!r})\n"
            f"eval_sha = {eval_sha!r}\n"
            "args = sys.argv[1:]\n"
            "data = json.loads(st_path.read_text())\n"
            "data['calls'].append(args)\n"
            "st_path.write_text(json.dumps(data))\n"
            "if '--protocol' in args:\n"
            "    print('option name Threads type spin default 1 min 1 max 256')\n"
            "    print('option name USI_Hash type spin default 256 min 1 max 131072')\n"
            "    print('usiok')\n"
            "    sys.exit(0)\n"
            "is_resume = '--resume' in args\n"
            "run_dir = pathlib.Path(args[args.index('--resume' if is_resume else '--run-dir') + 1])\n"
            "if not is_resume and run_dir.exists():\n"
            "    sys.stderr.write(f'run dir already exists: {run_dir}\\n')\n"
            "    sys.exit(2)\n"
            "(run_dir / 'pairs').mkdir(parents=True, exist_ok=True)\n"
            "prev_interrupted = False\n"
            "if is_resume:\n"
            "    manifest = json.loads((run_dir / 'manifest.json').read_text())\n"
            "    prev_sum = json.loads((run_dir / 'summary.json').read_text())\n"
            "    prev_interrupted = bool(prev_sum.get('interrupted') or prev_sum.get('invocation_active'))\n"
            "    seed = manifest['seed']\n"
            "    is_gsprt = manifest['mode']['kind'] == 'gsprt'\n"
            "else:\n"
            "    seed = int(args[args.index('--seed') + 1])\n"
            "    cand = args[args.index('--candidate') + 1].removeprefix('commit:')\n"
            "    base = args[args.index('--baseline') + 1]\n"
            "    conc = int(args[args.index('--concurrency') + 1])\n"
            "    is_gsprt = 'gsprt' in args\n"
            "if is_resume and not is_gsprt:\n"
            "    invs = json.loads((run_dir / 'invocations.json').read_text())\n"
            "    pairs = invs[-1]['target_pairs']\n"
            "    if len(list((run_dir / 'pairs').glob('*.json'))) == pairs:\n"
            "        # Real Rust match_runner mod.rs:243,313: has_new_work is false -> exits 0 without touching summary.json!\n"
            "        sys.exit(0)\n"
            "if is_resume and is_gsprt and data.get('replay_no_new_work_ltc'):\n"
            "    # Real Rust match_runner mod.rs:243,313: saved pairs already cross LLR -> exits 0 without touching summary.json!\n"
            "    print(f'seed: {seed}')\n"
            "    print('summary: mode=gsprt pairs=1 valid_pairs=1 discarded_pairs=0')\n"
            "    print('pentanomial: [1, 0, 0, 0, 0]')\n"
            "    print('llr: -2.9600000000')\n"
            "    print('decision: H0')\n"
            "    print('engine_failures: illegal_moves=0 crashes=0 timeouts=0 time_forfeits=0 rejected_moves=0')\n"
            "    print('elapsed: 0.001000 s')\n"
            "    sys.exit(0)\n"
            "if is_gsprt:\n"
            "    if not is_resume:\n"
            "        base_hash = base.removeprefix('commit:')\n"
            "        cand_opts = [args[i + 1].split('=', 1) for i, a in enumerate(args) if a == '--candidate-option']\n"
            "        base_opts = [args[i + 1].split('=', 1) for i, a in enumerate(args) if a == '--baseline-option']\n"
            "        (run_dir / 'manifest.json').write_text(json.dumps({\n"
            "            'format_version': 8, 'ponder': False, 'seed': seed, 'rules_source': 'JCSA', 'canonical_rules': ['L1'],\n"
            "            'max_ply': 4096, 'response_timeout_secs': 120,\n"
            "            'mode': {'kind': 'gsprt', 'h0_elo': 0.0, 'h1_elo': 10.0, 'alpha': 0.05, 'beta': 0.05},\n"
            "            'candidate': {'identity': {'kind': 'commit', 'hash': cand, 'sha256': 'c'*64, 'args': [], 'working_directory': os.getcwd()},\n"
            "                          'limit': {'kind': 'time', 'base_ms': 60000, 'increment_ms': 200, 'byoyomi_ms': 0},\n"
            "                          'options': cand_opts, 'network_sha256': eval_sha},\n"
            "            'baseline': {'identity': {'kind': 'commit', 'hash': base_hash, 'sha256': 'b'*64, 'args': [], 'working_directory': os.getcwd()},\n"
            "                         'limit': {'kind': 'time', 'base_ms': 60000, 'increment_ms': 200, 'byoyomi_ms': 0},\n"
            "                         'options': base_opts, 'network_sha256': eval_sha},\n"
            "            'engine_threads': {'candidate': 1, 'baseline': 1}, 'hash_mb': {'candidate': 256, 'baseline': 256}, 'concurrency': conc,\n"
            "        }))\n"
            "    target_p = int(args[args.index('--target-pairs') + 1]) if '--target-pairs' in args else (int(args[args.index('--max-pairs') + 1]) if '--max-pairs' in args else 100000)\n"
            "    invs = json.loads((run_dir / 'invocations.json').read_text()) if (run_dir / 'invocations.json').exists() else []\n"
            "    invs.append({'target_pairs': target_p})\n"
            "    (run_dir / 'invocations.json').write_text(json.dumps(invs))\n"
            "    (run_dir / 'summary.json').write_text(json.dumps({'active_wall_time_ns': 1000000000, 'interrupted': prev_interrupted, 'invocation_active': True}))\n"
            "    g = {'candidate_color': 'black', 'candidate_cpu_time_ns': 1000, 'baseline_cpu_time_ns': 1000,\n"
            "         'candidate_peak_rss_bytes': 1000, 'baseline_peak_rss_bytes': 1000, 'turns': [],\n"
            "         'termination': {'kind': 'adjudicated_win', 'winner': 'white', 'reason': 'RoyalExtinction'}}\n"
            "    (run_dir / 'pairs/00000000000000000001.json').write_text(json.dumps({'pair_number': 1, 'pair_seed': 1, 'opening': {'seed': 1, 'moves': []}, 'category': 0, 'games': [g, {**g, 'candidate_color': 'white', 'termination': {**g['termination'], 'winner': 'black'}}]}))\n"
            "    if data.get('create_stop_on_first_ltc'):\n"
            "        data['create_stop_on_first_ltc'] = False\n"
            "        st_path.write_text(json.dumps(data))\n"
            "        stop_path.write_text('stop\\n')\n"
            "        signal.pause()\n"
            "    if data.get('pause_on_ltc_until_interrupted'):\n"
            "        data['pause_on_ltc_until_interrupted'] = False\n"
            "        st_path.write_text(json.dumps(data))\n"
            "        (run_dir / 'ready').touch()\n"
            "        signal.pause()\n"
            "    (run_dir / 'summary.json').write_text(json.dumps({'active_wall_time_ns': 2000000000, 'interrupted': prev_interrupted, 'invocation_active': False}))\n"
            "    print(f'seed: {seed}')\n"
            "    print('summary: mode=gsprt pairs=1 valid_pairs=1 discarded_pairs=0')\n"
            "    print('pentanomial: [1, 0, 0, 0, 0]')\n"
            "    print('llr: -2.9600000000')\n"
            "    print('decision: H0')\n"
            "    print('engine_failures: illegal_moves=0 crashes=0 timeouts=0 time_forfeits=0 rejected_moves=0')\n"
            "    print('elapsed: 2.000000 s')\n"
            "else:\n"
            "    if not is_resume:\n"
            "        pairs = int(args[args.index('--pairs') + 1])\n"
            "        cand_opts = [args[i + 1].split('=', 1) for i, a in enumerate(args) if a == '--candidate-option']\n"
            "        (run_dir / 'manifest.json').write_text(json.dumps({\n"
            "            'format_version': 8, 'ponder': False, 'seed': seed, 'rules_source': 'L1,L3,P0,P5,P6,R2,E1,E2', 'canonical_rules': ['L1'],\n"
            "            'max_ply': 4096, 'response_timeout_secs': 120,\n"
            "            'mode': {'kind': 'elo'},\n"
            "            'candidate': {'identity': {'kind': 'commit', 'hash': cand, 'sha256': 'c'*64, 'args': [], 'working_directory': os.getcwd()},\n"
            "                          'limit': {'kind': 'time', 'base_ms': 937, 'increment_ms': 16, 'byoyomi_ms': 0},\n"
            "                          'options': cand_opts, 'network_sha256': eval_sha},\n"
            "            'baseline': {'identity': {'kind': 'command', 'program': base.removeprefix('cecp:'), 'args': [], 'protocol': 'cecp', 'working_directory': os.getcwd()},\n"
            "                         'limit': {'kind': 'time', 'base_ms': 60000, 'increment_ms': 1000, 'byoyomi_ms': 0},\n"
            "                         'options': [], 'network_sha256': None},\n"
            "            'engine_threads': {'candidate': 1, 'baseline': None}, 'hash_mb': {'candidate': 256, 'baseline': 256}, 'concurrency': conc,\n"
            "        }))\n"
            "        invs = [{'target_pairs': pairs}]\n"
            "    else:\n"
            "        invs = json.loads((run_dir / 'invocations.json').read_text())\n"
            "        pairs = invs[-1]['target_pairs']\n"
            "        invs.append({'target_pairs': pairs})\n"
            "    (run_dir / 'invocations.json').write_text(json.dumps(invs))\n"
            "    (run_dir / 'summary.json').write_text(json.dumps({'active_wall_time_ns': 500000000, 'interrupted': prev_interrupted, 'invocation_active': True}))\n"
            "    if data.get('create_stop_on_first_hachu'):\n"
            "        data['create_stop_on_first_hachu'] = False\n"
            "        st_path.write_text(json.dumps(data))\n"
            "        stop_path.write_text('stop\\n')\n"
            "        signal.pause()\n"
            "    for i in range(1, pairs + 1):\n"
            "        cat = None if i == pairs else (4 if i <= 58 else 0)\n"
            "        if cat is None:\n"
            "            term = {'kind': 'cutoff'}\n"
            "        elif i <= 3:\n"
            "            term = {'kind': 'forfeit', 'loser': 'white', 'reason': 'illegal_move'}\n"
            "        else:\n"
            "            term = {'kind': 'adjudicated_win', 'winner': 'black', 'reason': 'RoyalExtinction'}\n"
            "        g0 = {'candidate_color': 'black', 'candidate_cpu_time_ns': 1000, 'baseline_cpu_time_ns': 1000, 'candidate_peak_rss_bytes': 1000, 'baseline_peak_rss_bytes': 1000, 'turns': [], 'termination': term}\n"
            "        g1_term = {'kind': 'cutoff'} if cat is None else {'kind': 'adjudicated_win', 'winner': 'white' if cat == 4 else 'black', 'reason': 'RoyalExtinction'}\n"
            "        g1 = {**g0, 'candidate_color': 'white', 'termination': g1_term}\n"
            "        pfile = run_dir / 'pairs' / f'{i:020d}.json'\n"
            "        if not pfile.exists():\n"
            "            pfile.write_text(json.dumps({'pair_number': i, 'pair_seed': seed + i, 'opening': {'seed': seed + i, 'moves': []}, 'category': cat, 'games': [g0, g1]}))\n"
            "    (run_dir / 'summary.json').write_text(json.dumps({'active_wall_time_ns': 1000000000, 'interrupted': prev_interrupted, 'invocation_active': False}))\n",
            encoding="utf-8",
        )
        minase_bin.chmod(0o755)
        _git(repo, "branch", f"loop/{name}", start_commit)
        config = {
            "name": name,
            "deadline": deadline,
            "workstation_budget_hours": workstation_budget_hours,
            "kind_limits": {"strength": 10.0, "speed": 5.0},
            "bench_cpu": 0,
            "colab_budget_cu": 0.0,
            "colab_gpu": None,
            "vast_budget_usd": vast_budget_usd,
            "external_rl3_spent_usd": 0.0,
            "session_budget_usd": 10.0,
            "session_max_time_seconds": 1800,
            "session_max_cost_usd": 2.0,
            "notify_cmd": "/bin/true",
            "alphazero_root": str(ws / "az") if vast_budget_usd > 0 else None,
            "eval_file": str(eval_file),
            "eval_sha256": eval_sha,
            "hachu_bin": str(hachu_bin),
            "clock_python": sys.executable,
            "sysfs_cpus_path": "/dev/null",
            "engine_threads": 1,
            "hash_mb": 256,
            "minase_sha256": hashlib.sha256(minase_bin.read_bytes()).hexdigest(),
            "start_commit": start_commit,
        }
        (run_dir / "config.json").write_text(json.dumps(config) + "\n", encoding="utf-8")
        return runner.LoopRunner.load(repo_root=repo, data_loop_dir=data_loop, name=name), repo, start_commit, state_file

    def _fake_bin(self) -> Path:
        fake_bin = self.root / "fake-bin"
        fake_bin.mkdir(exist_ok=True)
        (fake_bin / "compute").write_text('#!/bin/sh\nexec "$@"\n', encoding="utf-8")
        (fake_bin / "compute").chmod(0o755)
        (fake_bin / "lscpu").write_text("#!/bin/sh\nprintf '0,0\\n0,1\\n0,2\\n0,3\\n'\n", encoding="utf-8")
        (fake_bin / "lscpu").chmod(0o755)
        (fake_bin / "ps").write_text("#!/bin/sh\nexit 0\n", encoding="utf-8")
        (fake_bin / "ps").chmod(0o755)
        return fake_bin

    def test_natural_completion_with_two_adoptions_runs_overall_ltc_and_hachu_even_when_workstation_budget_exhausted_without_reverting_or_counting_ltc_h0(self):
        loop_runner, repo, start_commit, _ = self._build_loop_runner("nat2", workstation_budget_hours=1.0)
        c1 = _commit_file(repo, start_commit, "crates/minase/src/search/alphabeta/search.rs", "pub fn c1() {}\n", "feat: c1")
        c2 = _commit_file(repo, c1, "crates/minase/src/search/alphabeta/search.rs", "pub fn c2() {}\n", "feat: c2")
        _git(repo, "update-ref", "refs/heads/loop/nat2", c2)

        loop_runner.shared_ledger.record_proposal_outcome(run_name="prev", proposal_id="p1", stage="ltc", outcome="H0")
        loop_runner.shared_ledger.record_proposal_outcome(run_name="prev", proposal_id="p2", stage="ltc", outcome="H0")
        self.assertEqual(loop_runner.shared_ledger.consecutive_ltc_h0(), 2)

        loop_runner.run_ledger.append(
            {
                "event_type": "proposal_registered",
                "proposal_id": "p0001",
                "parent_proposal_id": None,
                "kind": "strength",
                "perspective": "該当なし",
                "claim": "novel pruning rule",
                "diagnosis": {"condition": "stc", "observed": "42%", "reason": "active"},
                "baseline_commit": start_commit,
                "proposal_commit": c1,
            }
        )
        loop_runner.run_ledger.append({"event_type": "branch_advanced", "proposal_id": "p0001", "stacked": False})
        loop_runner.run_ledger.append(
            {
                "event_type": "proposal_registered",
                "proposal_id": "p0002",
                "parent_proposal_id": None,
                "kind": "strength",
                "perspective": "2",
                "claim": "lion capture extension",
                "diagnosis": {"condition": "stc", "observed": "15%", "reason": "active"},
                "baseline_commit": c1,
                "proposal_commit": c2,
            }
        )
        loop_runner.run_ledger.append({"event_type": "branch_advanced", "proposal_id": "p0002", "stacked": False})
        loop_runner.run_ledger.append(
            {
                "event_type": "proposal_registered",
                "proposal_id": "p0003",
                "parent_proposal_id": None,
                "kind": "strength",
                "perspective": "1",
                "claim": "bad path touch",
                "diagnosis": {"condition": "stc", "observed": "1%", "reason": "try"},
                "baseline_commit": c2,
                "proposal_commit": c2,
            }
        )
        loop_runner.run_ledger.append(
            {"event_type": "proposal_updated", "proposal_id": "p0003", "status": "rejected", "reason": "forbidden path"}
        )
        loop_runner.run_ledger.append(
            {
                "event_type": "proposal_registered",
                "proposal_id": "p0004",
                "parent_proposal_id": None,
                "kind": "strength",
                "perspective": "3",
                "claim": "high rss table",
                "diagnosis": {"condition": "stc", "observed": "9%", "reason": "try"},
                "baseline_commit": c2,
                "proposal_commit": c2,
            }
        )
        loop_runner.run_ledger.append(
            {"event_type": "proposal_updated", "proposal_id": "p0004", "status": "held", "reason": "hold_for_user"}
        )
        loop_runner.run_ledger.append(
            {
                "event_type": "session_finished",
                "kind": "strength",
                "session_id": "s1",
                "outcome": "failed",
                "cost_usd": 0.45,
                "reason": "timeout",
                "out_of_scope_ideas": "Add mate-search benchmark harness for df-pn.",
            }
        )
        loop_runner.run_ledger.append(
            {"event_type": "kind_time_recorded", "kind": "strength", "workstation_seconds": 3600.0}
        )

        fake_bin = self._fake_bin()
        with mock.patch.dict(os.environ, {"PATH": str(fake_bin) + os.pathsep + os.environ["PATH"]}):
            loop_runner.run()

        state = loop_runner.run_ledger.derive_state()
        self.assertEqual(state.run_status, "completed")
        self.assertEqual(_git(repo, "rev-parse", "refs/heads/loop/nat2"), c2)
        self.assertEqual(loop_runner.shared_ledger.consecutive_ltc_h0(), 2)
        for name, commit in (("audit-overall-ltc", c2), ("audit-hachu-start", start_commit), ("audit-hachu-head", c2)):
            with self.subTest(audit=name):
                manifest = json.loads((loop_runner.directory / "matches" / name / "manifest.json").read_text())
                self.assertEqual(manifest["candidate"]["identity"]["hash"], commit)

        seed_ltc = json.loads((loop_runner.directory / "matches/audit-overall-ltc/manifest.json").read_text())["seed"]
        seed_start = json.loads((loop_runner.directory / "matches/audit-hachu-start/manifest.json").read_text())["seed"]
        seed_head = json.loads((loop_runner.directory / "matches/audit-hachu-head/manifest.json").read_text())["seed"]
        ordered_seeds = sorted([seed_ltc, seed_start, seed_head])
        self.assertGreaterEqual(ordered_seeds[1] - ordered_seeds[0], 1_000_000)
        self.assertGreaterEqual(ordered_seeds[2] - ordered_seeds[1], 1_000_000)

        hachu_head_md = (loop_runner.directory / "measurements/audit-hachu-head.md").read_text(encoding="utf-8")
        self.assertIn("3 件", hachu_head_md)
        self.assertIn("1 ペア", hachu_head_md)
        self.assertIn("L1,L3,P0,P5,P6,R2,E1,E2", hachu_head_md)

        retro_text = (loop_runner.directory / "retrospective.md").read_text(encoding="utf-8")
        t1_block = retro_text[
            retro_text.index("## 観点が該当なしだった採用項目") : retro_text.index("## 暫定値と実行記録")
        ]
        self.assertIn("novel pruning rule", t1_block)
        self.assertNotIn("lion capture extension", t1_block)
        self.assertIn("max_resource_ratio", retro_text)
        self.assertIn("max_parent_nps_width", retro_text)
        self.assertIn("min_cumulative_nps_gain", retro_text)
        reasons = retro_text.split("## 棄却と保留および失敗の理由\n", 1)[1].split("\n## ", 1)[0]
        self.assertCountEqual(
            reasons.strip().splitlines()[2:],
            ["| rejected | forbidden path | 1 |", "| held | hold_for_user | 1 |", "| セッション失敗 | timeout | 1 |"],
        )
        self.assertIn("Add mate-search benchmark harness for df-pn.", retro_text)
        self.assertIn("不正着手 3 件", retro_text)
        self.assertIn("破棄 1 ペア", retro_text)
        self.assertNotIn("—", retro_text)
        self.assertNotIn("―", retro_text)

    def test_single_stacked_speed_adoption_counts_as_one_adoption_and_runs_only_hachu_not_overall_ltc(self):
        loop_runner, repo, start_commit, _ = self._build_loop_runner("stack1")
        s1 = _commit_file(repo, start_commit, "crates/minase/src/search/alphabeta/search.rs", "pub fn s1() {}\n", "perf: s1")
        s2 = _commit_file(repo, s1, "crates/minase/src/search/alphabeta/search.rs", "pub fn s2() {}\n", "perf: s2")
        _git(repo, "update-ref", "refs/heads/loop/stack1", s2)

        for pid, parent_c, cur_c, persp in (("p0001", start_commit, s1, "該当なし"), ("p0002", s1, s2, "3")):
            loop_runner.run_ledger.append(
                {
                    "event_type": "proposal_registered",
                    "proposal_id": pid,
                    "parent_proposal_id": None,
                    "kind": "speed",
                    "perspective": persp,
                    "claim": f"speed {pid}",
                    "diagnosis": {"condition": "bench", "observed": "+2%", "reason": "ok"},
                    "baseline_commit": parent_c,
                    "proposal_commit": cur_c,
                }
            )
            loop_runner.run_ledger.append({"event_type": "branch_advanced", "proposal_id": pid, "stacked": True})
        loop_runner.run_ledger.append(
            {
                "event_type": "proposal_registered",
                "proposal_id": "p0003",
                "parent_proposal_id": None,
                "kind": "speed",
                "perspective": "stacked_gate",
                "claim": "speed stack gate",
                "diagnosis": {"condition": "bench", "observed": "1.04", "reason": "ok"},
                "baseline_commit": start_commit,
                "proposal_commit": s2,
                "constituent_commits": [s1, s2],
            }
        )
        loop_runner.run_ledger.append(
            {"event_type": "branch_advanced", "proposal_id": "p0003", "stacked": False, "constituent_commits": [s1, s2]}
        )
        for kind_name in ("strength", "speed", "cleanup", "training"):
            loop_runner.run_ledger.append({"event_type": "kind_completed", "kind": kind_name, "decision": "done"})

        fake_bin = self._fake_bin()
        with mock.patch.dict(os.environ, {"PATH": str(fake_bin) + os.pathsep + os.environ["PATH"]}):
            loop_runner.run()

        self.assertEqual(loop_runner.run_ledger.derive_state().run_status, "completed")
        self.assertFalse((loop_runner.directory / "matches/audit-overall-ltc").exists())
        self.assertTrue((loop_runner.directory / "matches/audit-hachu-start/summary.json").is_file())
        self.assertTrue((loop_runner.directory / "matches/audit-hachu-head/summary.json").is_file())
        for name, commit in (("audit-hachu-start", start_commit), ("audit-hachu-head", s2)):
            with self.subTest(audit=name):
                manifest = json.loads((loop_runner.directory / "matches" / name / "manifest.json").read_text())
                self.assertEqual(manifest["candidate"]["identity"]["hash"], commit)
        retro_text = (loop_runner.directory / "retrospective.md").read_text(encoding="utf-8")
        self.assertIn("audit-overall-ltc は採用件数が2件未満", retro_text)
        t1_stack = retro_text[
            retro_text.index("## 観点が該当なしだった採用項目") : retro_text.index("## 暫定値と実行記録")
        ]
        self.assertIn("speed p0001", t1_stack)
        self.assertNotIn("speed p0002", t1_stack)

    def test_zero_adoptions_skips_both_overall_ltc_and_hachu_and_writes_retrospective(self):
        loop_runner, _, _, _ = self._build_loop_runner("zero0")
        for kind_name in ("strength", "speed", "cleanup", "training"):
            loop_runner.run_ledger.append({"event_type": "kind_completed", "kind": kind_name, "decision": "empty"})

        fake_bin = self._fake_bin()
        with mock.patch.dict(os.environ, {"PATH": str(fake_bin) + os.pathsep + os.environ["PATH"]}):
            loop_runner.run()

        self.assertEqual(loop_runner.run_ledger.derive_state().run_status, "completed")
        self.assertFalse((loop_runner.directory / "matches/audit-overall-ltc").exists())
        self.assertFalse((loop_runner.directory / "matches/audit-hachu-start").exists())
        self.assertFalse((loop_runner.directory / "matches/audit-hachu-head").exists())
        retro = (loop_runner.directory / "retrospective.md").read_text(encoding="utf-8")
        self.assertIn("audit-overall-ltc は採用件数が2件未満", retro)
        self.assertIn("audit-hachu-start と audit-hachu-head は採用件数が0件", retro)

    @staticmethod
    def _audit_clock(read_now):
        class AuditDateTime(datetime):
            @classmethod
            def now(cls, tz=None):
                return read_now().astimezone(tz)

        return mock.patch.object(runner, "datetime", AuditDateTime)

    def _started_audit_run(self, name, deadline, *, adoptions, complete_kinds=True):
        lr, repo, start, state_file = self._build_loop_runner(name, deadline=deadline.isoformat())
        parent = start
        for index in range(adoptions):
            pid = f"p{index + 1:04d}"
            candidate = _commit_file(
                repo, parent, "crates/minase/src/search/alphabeta/search.rs",
                f"pub fn change_{index}() {{}}\n", f"feat: adoption {index + 1}",
            )
            lr.run_ledger.append({
                "event_type": "proposal_registered", "proposal_id": pid, "parent_proposal_id": None,
                "kind": "strength", "perspective": "1", "claim": pid, "baseline_commit": parent,
                "proposal_commit": candidate, "diagnosis": {"condition": "stc", "observed": "10", "reason": "ok"},
            })
            lr.run_ledger.append({"event_type": "branch_advanced", "proposal_id": pid, "stacked": False})
            parent = candidate
        _git(repo, "update-ref", f"refs/heads/{lr.branch}", parent)
        if complete_kinds:
            for kind in ("strength", "speed", "cleanup", "training"):
                lr.run_ledger.append({"event_type": "kind_completed", "kind": kind, "decision": "done"})
        return lr, start, state_file

    def test_audit_deadline_accepts_exact_and_surplus_time_but_skips_shortfall(self):
        now = datetime(2026, 12, 24, 12, tzinfo=timezone.utc)
        fake_bin = self._fake_bin()
        names = ("audit-overall-ltc", "audit-hachu-start", "audit-hachu-head")
        for adoptions, hours, delta, expected in (
            (2, 26, -1, (False, True, True)),
            (2, 26, 0, (True, True, True)),
            (2, 26, 1, (True, True, True)),
            (1, 2, -1, (False, False, False)),
            (1, 2, 0, (False, True, True)),
            (1, 2, 1, (False, True, True)),
        ):
            with self.subTest(adoptions=adoptions, seconds_from_boundary=delta):
                lr, _, _ = self._started_audit_run(
                    f"deadline-{adoptions}-{delta + 1}", now + timedelta(hours=hours, seconds=delta),
                    adoptions=adoptions,
                )
                with (
                    self._audit_clock(lambda: now),
                    mock.patch.dict(os.environ, {"PATH": str(fake_bin) + os.pathsep + os.environ["PATH"]}),
                ):
                    lr.run()
                self.assertEqual(lr.status()["status"], "completed")
                self.assertEqual(
                    {name: (lr.directory / "matches" / name / "summary.json").is_file() for name in names},
                    dict(zip(names, expected, strict=True)),
                )

    def test_session_does_not_start_inside_audit_time_reserve(self):
        now = datetime(2026, 12, 24, 12, tzinfo=timezone.utc)
        fake_bin = self._fake_bin()
        hachu_hours = retrospective.HACHU_AUDIT_ESTIMATED_HOURS
        ltc_hours = retrospective.OVERALL_LTC_ESTIMATED_HOURS
        for adoptions, hours, expected_hachu in (
            (1, hachu_hours, False),
            (2, hachu_hours + ltc_hours, True),
        ):
            with self.subTest(adoptions=adoptions):
                lr, _, _ = self._started_audit_run(
                    f"session-reserve-{adoptions}", now + timedelta(hours=hours, seconds=-1),
                    adoptions=adoptions, complete_kinds=False,
                )
                with (
                    self._audit_clock(lambda: now),
                    mock.patch.dict(os.environ, {"PATH": str(fake_bin) + os.pathsep + os.environ["PATH"]}),
                    mock.patch("scripts.loop.session.OmpSessionRunner",
                               return_value=lambda **_: self.fail("new session consumed the audit time reserve")),
                ):
                    lr.run()
                self.assertEqual(lr.status()["status"], "completed")
                self.assertEqual((lr.directory / "matches/audit-hachu-start/summary.json").is_file(), expected_hachu)

    def test_completed_hachu_start_leaves_only_head_time_to_reserve(self):
        now = datetime(2026, 12, 24, 12, tzinfo=timezone.utc)
        fake_bin = self._fake_bin()
        for seconds, expected_head, expected_shortfall in (
            (1800, False, True), (3599, False, True), (3600, True, False),
        ):
            with self.subTest(seconds=seconds):
                lr, start, state_file = self._started_audit_run(
                    f"dlhead-{seconds}", now + timedelta(seconds=seconds), adoptions=1,
                )
                seed = lr.shared_ledger.allocate_seed(lr.name, "audit-hachu-start")
                start_path = lr.directory / "matches/audit-hachu-start"
                write_elo_match_dir(
                    start_path, seed=seed, cand_commit=start,
                    hachu_bin=lr.config["hachu_bin"], eval_sha=lr.config["eval_sha256"], eval_file=lr.config["eval_file"],
                )
                manifest_before = (start_path / "manifest.json").read_bytes()
                with (
                    self._audit_clock(lambda: now),
                    mock.patch.dict(os.environ, {"PATH": str(fake_bin) + os.pathsep + os.environ["PATH"]}),
                ):
                    lr.run()
                self.assertEqual(lr.status()["status"], "completed")
                self.assertEqual((start_path / "manifest.json").read_bytes(), manifest_before)
                head = lr.directory / "matches/audit-hachu-head"
                self.assertEqual(head.is_dir(), expected_head)
                self.assertEqual(len(json.loads(state_file.read_text())["calls"]), int(expected_head))
                report = (lr.directory / "retrospective.md").read_text(encoding="utf-8")
                checks = report.split("## 終了時の確認\n", 1)[1].split("\n## ", 1)[0]
                self.assertEqual("audit-hachu-head は期限までの残り時間不足" in checks, expected_shortfall)
                _, _, after_start = checks.partition("### audit-hachu-start\n")
                self.assertIn("全 100 ペア", after_start.split("\n### ", 1)[0])

    def test_audit_deadline_expiry_after_start_interrupts_and_preserves_seed_for_resume(self):
        now = datetime(2026, 12, 24, 12, tzinfo=timezone.utc)
        deadline = now + timedelta(hours=27)
        lr, _, state_file = self._started_audit_run("dlmid", deadline, adoptions=2)
        data = json.loads(state_file.read_text())
        data["pause_on_ltc_until_interrupted"] = True
        state_file.write_text(json.dumps(data))
        match_dir = lr.directory / "matches/audit-overall-ltc"
        ready = match_dir / "ready"
        fake_bin = self._fake_bin()
        with mock.patch.dict(os.environ, {"PATH": str(fake_bin) + os.pathsep + os.environ["PATH"]}):
            with self._audit_clock(lambda: deadline if ready.is_file() else now):
                lr.run()
            self.assertEqual(lr.status()["status"], "interrupted")
            self.assertTrue(ready.is_file())
            self.assertFalse((lr.directory / "retrospective.md").exists())
            old_seed = json.loads((match_dir / "manifest.json").read_text())["seed"]
            with self._audit_clock(lambda: deadline):
                lr.extend(deadline=(deadline + timedelta(hours=3)).isoformat())
                lr.run()
        self.assertEqual(lr.status()["status"], "completed")
        self.assertEqual(json.loads((match_dir / "manifest.json").read_text())["seed"], old_seed)
        self.assertIn(["match", "run", "--resume", str(match_dir)], json.loads(state_file.read_text())["calls"])

    def test_audit_stop_resumes_after_partial_initialization(self):
        lr_stop, repo, start_commit, st_file = self._build_loop_runner("stop_audit")
        c1 = _commit_file(repo, start_commit, "crates/minase/src/search/alphabeta/search.rs", "pub fn c1() {}\n", "feat: c1")
        c2 = _commit_file(repo, c1, "crates/minase/src/search/alphabeta/search.rs", "pub fn c2() {}\n", "feat: c2")
        _git(repo, "update-ref", "refs/heads/loop/stop_audit", c2)
        for pid, base_c, cur_c in (("p0001", start_commit, c1), ("p0002", c1, c2)):
            lr_stop.run_ledger.append(
                {
                    "event_type": "proposal_registered",
                    "proposal_id": pid,
                    "parent_proposal_id": None,
                    "kind": "strength",
                    "perspective": "1",
                    "claim": pid,
                    "diagnosis": {"condition": "stc", "observed": "10", "reason": "ok"},
                    "baseline_commit": base_c,
                    "proposal_commit": cur_c,
                }
            )
            lr_stop.run_ledger.append({"event_type": "branch_advanced", "proposal_id": pid, "stacked": False})
        for kind_name in ("strength", "speed", "cleanup", "training"):
            lr_stop.run_ledger.append({"event_type": "kind_completed", "kind": kind_name, "decision": "done"})

        # Simulate a prior crash during directory init (manifest.json written, summary.json missing, 0 pairs)
        crashed_dir = lr_stop.directory / "matches/audit-overall-ltc"
        (crashed_dir / "pairs").mkdir(parents=True)
        (crashed_dir / "manifest.json").write_text('{"format_version": 8}\n', encoding="utf-8")

        data = json.loads(st_file.read_text(encoding="utf-8"))
        data["create_stop_on_first_ltc"] = True
        data["create_stop_on_first_hachu"] = True
        st_file.write_text(json.dumps(data), encoding="utf-8")

        fake_bin = self._fake_bin()
        with mock.patch.dict(os.environ, {"PATH": str(fake_bin) + os.pathsep + os.environ["PATH"]}):
            # 1st run: cleans partial init dir, starts overall LTC, interrupted by STOP
            lr_stop.run()
            self.assertEqual(lr_stop.run_ledger.derive_state().run_status, "interrupted")
            seed_first = json.loads((lr_stop.directory / "matches/audit-overall-ltc/manifest.json").read_text())["seed"]

            # 2nd run: resumes overall LTC (writing interrupted=True, invocation_active=False!), then interrupted by STOP during HaChu
            (lr_stop.directory / "STOP").unlink()
            lr_stop.run()
            self.assertEqual(lr_stop.run_ledger.derive_state().run_status, "interrupted")
            ltc_sum = json.loads((lr_stop.directory / "matches/audit-overall-ltc/summary.json").read_text())
            self.assertTrue(ltc_sum["interrupted"])
            self.assertFalse(ltc_sum["invocation_active"])

            # 3rd run: resumes HaChu (writing interrupted=True, invocation_active=False!) and completes!
            (lr_stop.directory / "STOP").unlink()
            lr_stop.run()

        self.assertEqual(lr_stop.run_ledger.derive_state().run_status, "completed")
        hachu_start_sum = json.loads((lr_stop.directory / "matches/audit-hachu-start/summary.json").read_text())
        self.assertTrue(hachu_start_sum["interrupted"])
        self.assertFalse(hachu_start_sum["invocation_active"])
        seed_resumed = json.loads((lr_stop.directory / "matches/audit-overall-ltc/manifest.json").read_text())["seed"]
        self.assertEqual(seed_first, seed_resumed)

    def test_extending_with_new_head_archives_superseded_audit(self):
        fake_bin = self._fake_bin()
        lr_ext, repo_ext, start_ext, st_ext = self._build_loop_runner("ext_head")
        e1 = _commit_file(repo_ext, start_ext, "crates/minase/src/search/alphabeta/search.rs", "pub fn e1() {}\n", "feat: e1")
        e2 = _commit_file(repo_ext, e1, "crates/minase/src/search/alphabeta/search.rs", "pub fn e2() {}\n", "feat: e2")
        e3 = _commit_file(repo_ext, e2, "crates/minase/src/search/alphabeta/search.rs", "pub fn e3() {}\n", "feat: e3")
        _git(repo_ext, "update-ref", "refs/heads/loop/ext_head", e2)
        for pid, base_c, cur_c in (("p0001", start_ext, e1), ("p0002", e1, e2)):
            lr_ext.run_ledger.append(
                {
                    "event_type": "proposal_registered",
                    "proposal_id": pid,
                    "parent_proposal_id": None,
                    "kind": "strength",
                    "perspective": "1",
                    "claim": pid,
                    "diagnosis": {"condition": "stc", "observed": "10", "reason": "ok"},
                    "baseline_commit": base_c,
                    "proposal_commit": cur_c,
                }
            )
            lr_ext.run_ledger.append({"event_type": "branch_advanced", "proposal_id": pid, "stacked": False})
        for kind_name in ("strength", "speed", "cleanup", "training"):
            lr_ext.run_ledger.append({"event_type": "kind_completed", "kind": kind_name, "decision": "done"})
        d_ext = json.loads(st_ext.read_text(encoding="utf-8"))
        d_ext["create_stop_on_first_hachu"] = True
        st_ext.write_text(json.dumps(d_ext), encoding="utf-8")
        with mock.patch.dict(os.environ, {"PATH": str(fake_bin) + os.pathsep + os.environ["PATH"]}):
            lr_ext.run()
            self.assertEqual(lr_ext.run_ledger.derive_state().run_status, "interrupted")
            old_ltc_path = lr_ext.directory / "matches/audit-overall-ltc"
            old_manifest = json.loads((old_ltc_path / "manifest.json").read_text())
            old_ltc_seed = old_manifest["seed"]
            old_pairs = {p.name: p.read_bytes() for p in (old_ltc_path / "pairs").glob("*.json")}
            self.assertTrue(old_pairs)
            commands = (old_ltc_path.with_suffix(".commands")).read_text()
            lr_ext.extend(add_workstation_budget_hours=1)
            (lr_ext.directory / "STOP").unlink()
            # Simulate a 3rd adoption e3 added after extending
            _git(repo_ext, "update-ref", "refs/heads/loop/ext_head", e3)
            lr_ext.run_ledger.append(
                {
                    "event_type": "proposal_registered",
                    "proposal_id": "p0003",
                    "parent_proposal_id": None,
                    "kind": "strength",
                    "perspective": "1",
                    "claim": "p0003",
                    "diagnosis": {"condition": "stc", "observed": "10", "reason": "ok"},
                    "baseline_commit": e2,
                    "proposal_commit": e3,
                }
            )
            lr_ext.run_ledger.append({"event_type": "branch_advanced", "proposal_id": "p0003", "stacked": False})
            lr_ext.run()

        self.assertEqual(lr_ext.run_ledger.derive_state().run_status, "completed")
        new_ltc_manifest = json.loads((lr_ext.directory / "matches/audit-overall-ltc/manifest.json").read_text())
        self.assertEqual(new_ltc_manifest["candidate"]["identity"]["hash"], e3)
        self.assertGreaterEqual(abs(new_ltc_manifest["seed"] - old_ltc_seed), 1_000_000)
        archived = lr_ext.directory / f"matches/superseded-audit-overall-ltc-{e2[:12]}"
        self.assertEqual(json.loads((archived / "manifest.json").read_text()), old_manifest)
        self.assertEqual({p.name: p.read_bytes() for p in (archived / "pairs").glob("*.json")}, old_pairs)
        archived_commands = archived / "audit-overall-ltc.commands"
        self.assertTrue(archived_commands.is_file(), archived_commands)
        self.assertEqual(archived_commands.read_text(), commands)

    def test_replaying_completed_audit_with_active_flag_reports_saved_result(self):
        fake_bin = self._fake_bin()
        lr_rep, repo_rep, start_rep, st_rep = self._build_loop_runner("replay_active")
        r1 = _commit_file(repo_rep, start_rep, "crates/minase/src/search/alphabeta/search.rs", "pub fn r1() {}\n", "feat: r1")
        r2 = _commit_file(repo_rep, r1, "crates/minase/src/search/alphabeta/search.rs", "pub fn r2() {}\n", "feat: r2")
        _git(repo_rep, "update-ref", "refs/heads/loop/replay_active", r2)
        for pid, base_c, cur_c in (("p0001", start_rep, r1), ("p0002", r1, r2)):
            lr_rep.run_ledger.append(
                {
                    "event_type": "proposal_registered",
                    "proposal_id": pid,
                    "parent_proposal_id": None,
                    "kind": "strength",
                    "perspective": "1",
                    "claim": pid,
                    "diagnosis": {"condition": "stc", "observed": "10", "reason": "ok"},
                    "baseline_commit": base_c,
                    "proposal_commit": cur_c,
                }
            )
            lr_rep.run_ledger.append({"event_type": "branch_advanced", "proposal_id": pid, "stacked": False})
        for kind_name in ("strength", "speed", "cleanup", "training"):
            lr_rep.run_ledger.append({"event_type": "kind_completed", "kind": kind_name, "decision": "done"})

        ltc_seed_rep = lr_rep.shared_ledger.allocate_seed("replay_active", f"audit-overall-ltc-{r2[:12]}")
        ltc_dir_rep = lr_rep.directory / "matches/audit-overall-ltc"
        (ltc_dir_rep / "pairs").mkdir(parents=True)
        (ltc_dir_rep / "manifest.json").write_text(
            json.dumps(
                {
                    "format_version": 8,
                    "ponder": False,
                    "seed": ltc_seed_rep,
                    "rules_source": "JCSA",
                    "canonical_rules": ["L1"],
                    "max_ply": 4096,
                    "response_timeout_secs": 120,
                    "mode": {"kind": "gsprt", "h0_elo": 0.0, "h1_elo": 10.0, "alpha": 0.05, "beta": 0.05},
                    "candidate": {
                        "identity": {"kind": "commit", "hash": r2, "sha256": "c" * 64, "args": [], "working_directory": "/tmp"},
                        "limit": {"kind": "time", "base_ms": 60000, "increment_ms": 200, "byoyomi_ms": 0},
                        "options": [["EvalFile", lr_rep.config["eval_file"]]],
                        "network_sha256": lr_rep.config["eval_sha256"],
                    },
                    "baseline": {
                        "identity": {"kind": "commit", "hash": start_rep, "sha256": "b" * 64, "args": [], "working_directory": "/tmp"},
                        "limit": {"kind": "time", "base_ms": 60000, "increment_ms": 200, "byoyomi_ms": 0},
                        "options": [["EvalFile", lr_rep.config["eval_file"]]],
                        "network_sha256": lr_rep.config["eval_sha256"],
                    },
                    "engine_threads": {"candidate": 1, "baseline": 1},
                    "hash_mb": {"candidate": 256, "baseline": 256},
                    "concurrency": 4,
                }
            )
            + "\n",
            encoding="utf-8",
        )
        (ltc_dir_rep / "invocations.json").write_text(json.dumps([{"target_pairs": 100000}]) + "\n", encoding="utf-8")
        (ltc_dir_rep / "summary.json").write_text(
            json.dumps({"active_wall_time_ns": 1000000000, "interrupted": False, "invocation_active": True}) + "\n",
            encoding="utf-8",
        )
        g_rep = {
            "candidate_color": "black",
            "candidate_cpu_time_ns": 1000,
            "baseline_cpu_time_ns": 1000,
            "candidate_peak_rss_bytes": 1000,
            "baseline_peak_rss_bytes": 1000,
            "turns": [],
            "termination": {"kind": "adjudicated_win", "winner": "white", "reason": "RoyalExtinction"},
        }
        (ltc_dir_rep / "pairs/00000000000000000001.json").write_text(
            json.dumps(
                {
                    "pair_number": 1,
                    "pair_seed": 1,
                    "opening": {"seed": 1, "moves": []},
                    "category": 0,
                    "games": [g_rep, {**g_rep, "candidate_color": "white", "termination": {**g_rep["termination"], "winner": "black"}}],
                }
            )
            + "\n",
            encoding="utf-8",
        )

        hachu_seed_rep = lr_rep.shared_ledger.allocate_seed("replay_active", "audit-hachu-start")
        write_elo_match_dir(
            lr_rep.directory / "matches/audit-hachu-start",
            seed=hachu_seed_rep,
            cand_commit=start_rep,
            hachu_bin=lr_rep.config["hachu_bin"],
            eval_sha=lr_rep.config["eval_sha256"],
            eval_file=lr_rep.config["eval_file"],
            invocation_active=True,
        )
        d_rep = json.loads(st_rep.read_text(encoding="utf-8"))
        d_rep["replay_no_new_work_ltc"] = True
        st_rep.write_text(json.dumps(d_rep), encoding="utf-8")

        with mock.patch.dict(os.environ, {"PATH": str(fake_bin) + os.pathsep + os.environ["PATH"]}):
            lr_rep.run()
        self.assertEqual(lr_rep.run_ledger.derive_state().run_status, "completed")
        self.assertIn("audit-overall-ltc", (lr_rep.directory / "retrospective.md").read_text(encoding="utf-8"))
        self.assertTrue((lr_rep.directory / "measurements/audit-overall-ltc.md").is_file())

    def test_finish_skips_conditional_audits_and_records_skipped_items_in_retrospective(self):
        loop_runner, repo, start_commit, _ = self._build_loop_runner("fin1")
        c1 = _commit_file(repo, start_commit, "crates/minase/src/search/alphabeta/search.rs", "pub fn c1() {}\n", "feat: c1")
        c2 = _commit_file(repo, c1, "crates/minase/src/search/alphabeta/search.rs", "pub fn c2() {}\n", "feat: c2")
        _git(repo, "update-ref", "refs/heads/loop/fin1", c2)
        for pid, base_c, cur_c in (("p0001", start_commit, c1), ("p0002", c1, c2)):
            loop_runner.run_ledger.append(
                {
                    "event_type": "proposal_registered",
                    "proposal_id": pid,
                    "parent_proposal_id": None,
                    "kind": "strength",
                    "perspective": "1",
                    "claim": pid,
                    "diagnosis": {"condition": "stc", "observed": "10", "reason": "ok"},
                    "baseline_commit": base_c,
                    "proposal_commit": cur_c,
                }
            )
            loop_runner.run_ledger.append({"event_type": "branch_advanced", "proposal_id": pid, "stacked": False})
        loop_runner.run_ledger.append({"event_type": "run_status", "status": "interrupted"})

        loop_runner.finish()
        self.assertEqual(loop_runner.run_ledger.derive_state().run_status, "completed")
        retro_text = (loop_runner.directory / "retrospective.md").read_text(encoding="utf-8")
        _, heading, rest = retro_text.partition("## 終了時の確認\n")
        self.assertTrue(heading, "missing end-of-run checks section")
        checks = rest.partition("\n## ")[0].splitlines()
        for name in ("audit-overall-ltc", "audit-hachu-start", "audit-hachu-head"):
            with self.subTest(audit=name):
                self.assertFalse((loop_runner.directory / "matches" / name).exists())
                lines = [line for line in checks if line.startswith(f"{name} ")]
                self.assertEqual(len(lines), 1, lines)
                self.assertIn("finish", lines[0])
                self.assertIn("省略", lines[0])

    def test_unconfirmed_vast_deletion_blocks_completion(self):
        loop_runner, _, _, _ = self._build_loop_runner("vast_hold", vast_budget_usd=30.0)
        for kind_name in ("strength", "speed", "cleanup", "training"):
            loop_runner.run_ledger.append({"event_type": "kind_completed", "kind": kind_name, "decision": "done"})
        notified = self.root / "notification"
        notify_cmd = self.root / "notify"
        notify_cmd.write_text(f'#!/bin/sh\nprintf "%s\\n" "$1" > "{notified}"\n', encoding="utf-8")
        notify_cmd.chmod(0o755)
        loop_runner.config["notify_cmd"] = str(notify_cmd)
        leftover = [{"id": 707, "label": "minase-loop-vast_hold-control-1", "actual_status": "stopped"}]
        with (
            mock.patch.object(loop_runner, "_external_measurement", return_value=False),
            mock.patch("scripts.vast.zero.zero_vast.check_auth_and_list_instances", return_value=(True, leftover)),
            mock.patch("scripts.vast.common.common.destroy", side_effect=RuntimeError("2FA expired")),
        ):
            loop_runner.run()
        self.assertEqual(loop_runner.run_ledger.derive_state().run_status, "needs_investigation")
        self.assertFalse((loop_runner.directory / "retrospective.md").exists())
        status = loop_runner.status()
        self.assertTrue(notified.is_file())
        self.assertEqual(notified.read_text().strip(), status["vast_disabled_reason"])
        self.assertIn("707", notified.read_text())
        self.assertIn("untracked stopped", notified.read_text())

    def test_finish_preserves_reservation_when_deleting_a_salvaged_rental_fails(self):
        lr, _, _, _ = self._build_loop_runner("salvaged", vast_budget_usd=30.0)
        notification = self.root / "salvaged-notification"
        notify_cmd = self.root / "notify-salvaged"
        notify_cmd.write_text(f'#!/bin/sh\nprintf "%s\\n" "$1" > "{notification}"\n', encoding="utf-8")
        notify_cmd.chmod(0o755)
        lr.config["notify_cmd"] = str(notify_cmd)
        label = "minase-loop-salvaged-control-1"
        reservation = "salvaged:control-1"
        lr.run_ledger.append(dict(event_type="training_branch_registered", branch_id="control-1",
                                  settings={}, generation_seed_offset=1_000_000, train_seed_base=2_000_000))
        lr.run_ledger.append(dict(event_type="intent_vast_create", branch_id="control-1", label=label,
                                  reservation_id=reservation))
        lr.run_ledger.append(dict(event_type="training_branch_updated", branch_id="control-1",
                                  verdict="renting", rental={"phase": "salvaged", "instance_id": 707}))
        lr.shared_ledger.reserve_vast_budget(
            reservation_id=reservation, run_name="salvaged", amount_usd=5,
            run_budget_usd=30, external_rl3_spent_usd=0,
        )
        lr.run_ledger.append({"event_type": "run_status", "status": "interrupted"})
        leftover = [{"id": 707, "label": label, "actual_status": "stopped"}]
        with (
            mock.patch("scripts.vast.zero.zero_vast.check_auth_and_list_instances", return_value=(True, leftover)),
            mock.patch("scripts.vast.common.common.destroy", side_effect=RuntimeError("2FA expired")),
        ):
            lr.finish()
        status = lr.status()
        self.assertEqual(status["status"], "needs_investigation")
        self.assertEqual(status["remaining_vast_usd"], 25)
        self.assertIn(reservation, lr.run_ledger.derive_state().pending_vast_intents)
        self.assertFalse((lr.directory / "retrospective.md").exists())
        self.assertTrue(notification.is_file())
        reason = notification.read_text().strip()
        self.assertIn("707", reason)
        self.assertIn("2FA expired", reason)
        self.assertEqual(status["vast_disabled_reason"], reason)

    def test_failed_finish_preserves_pending_proposals_for_extend_and_succeeds_after_resolution(self):
        lr_unsettled, repo, start_commit, _ = self._build_loop_runner("unsettled_hold", vast_budget_usd=30.0)
        cand = _commit_file(repo, start_commit, "crates/minase/src/search/alphabeta/search.rs", "pub fn p() {}\n", "feat: p")
        lr_unsettled.run_ledger.append(
            {
                "event_type": "proposal_registered",
                "proposal_id": "p0001",
                "parent_proposal_id": None,
                "kind": "strength",
                "perspective": "1",
                "claim": "in-flight candidate",
                "diagnosis": {"condition": "stc", "observed": "10", "reason": "ok"},
                "baseline_commit": start_commit,
                "proposal_commit": cand,
            }
        )
        lr_unsettled.shared_ledger.reserve_vast_budget(
            reservation_id="unsettled_hold:orphan",
            run_name="unsettled_hold",
            amount_usd=5.0,
            run_budget_usd=30.0,
            external_rl3_spent_usd=0.0,
        )
        lr_unsettled.run_ledger.append({"event_type": "run_status", "status": "interrupted"})
        with mock.patch("scripts.vast.zero.zero_vast.check_auth_and_list_instances", return_value=(True, [])):
            lr_unsettled.finish()
        state_blocked = lr_unsettled.run_ledger.derive_state()
        self.assertEqual(state_blocked.run_status, "needs_investigation")
        # CRITICAL: failed finish() MUST NOT have marked pending p0001 as unadopted_on_finish!
        self.assertEqual(state_blocked.proposals["p0001"].status, "pending")
        self.assertFalse((lr_unsettled.directory / "retrospective.md").exists())

        # Resolve unsettled reservation -> extend() keeps p0001 pending, and a subsequent finish() cleanly completes!
        lr_unsettled.shared_ledger.settle_vast_budget(
            reservation_id="unsettled_hold:orphan",
            actual_cost_usd=1.25,
            run_name="unsettled_hold",
        )
        with mock.patch("scripts.vast.zero.zero_vast.check_auth_and_list_instances", return_value=(True, [])):
            lr_unsettled.extend(add_workstation_budget_hours=1.0)
            self.assertEqual(lr_unsettled.run_ledger.derive_state().proposals["p0001"].status, "pending")
            lr_unsettled.finish()
        state_done = lr_unsettled.run_ledger.derive_state()
        self.assertEqual(state_done.run_status, "completed")
        self.assertEqual(state_done.proposals["p0001"].status, "unadopted_on_finish")
        self.assertTrue((lr_unsettled.directory / "retrospective.md").is_file())

    def test_branch_commit_mismatch_blocks_finish_without_abandoning_pending_proposal(self):
        lr_mis, repo2, start2, _ = self._build_loop_runner("mismatch_hold")
        rogue = _commit_file(repo2, start2, "crates/minase/src/search/alphabeta/search.rs", "pub fn r() {}\n", "feat: r")
        _git(repo2, "update-ref", "refs/heads/loop/mismatch_hold", rogue)
        lr_mis.run_ledger.append(
            {
                "event_type": "proposal_registered",
                "proposal_id": "p0001",
                "parent_proposal_id": None,
                "kind": "strength",
                "perspective": "1",
                "claim": "still pending",
                "diagnosis": {"condition": "stc", "observed": "10", "reason": "ok"},
                "baseline_commit": start2,
                "proposal_commit": rogue,
            }
        )
        lr_mis.run_ledger.append({"event_type": "run_status", "status": "interrupted"})
        lr_mis.finish()
        state_mis = lr_mis.run_ledger.derive_state()
        self.assertEqual(state_mis.run_status, "needs_investigation")
        self.assertEqual(state_mis.proposals["p0001"].status, "pending")
        self.assertFalse((lr_mis.directory / "retrospective.md").exists())


if __name__ == "__main__":
    unittest.main()
