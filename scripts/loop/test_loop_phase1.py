#!/usr/bin/env python3
"""無人改善ループ（フェーズ1）の公開契約と判断境界を検証する。

根拠:
- docs/plans/archived/unattended-improvement-loop.md（改善の種別、進行、台帳、保護、棋力の種別の進め方、実装フェーズ、検証）
- docs/guides/sprt.md（段階ゲートSTC/LTCの振分け・採用条件、異常時の裁定、測定結果の記録）
"""

from __future__ import annotations

from contextlib import contextmanager, redirect_stderr, redirect_stdout
import hashlib
import io
import json
import os
from pathlib import Path
import select
import socket
import subprocess
import sys
import tempfile
from types import SimpleNamespace
import unittest
from unittest import mock

sys.path.insert(0, str(Path(__file__).resolve().parent))

import guards
import kinds
import ledger
import loop
import match_exec
import runner


SAMPLE_PARAMS_RS = """\
parameters! {
    /// LMR除数。
    LmrDivisor(lmr_divisor): 201, 100, 400;
    /// 評価値下落の時間係数。
    TimeFallingIteration(time_falling_iteration): 1351, 0, 5000;
    /// 残り時間差の時間係数。
    TimeAdvantage(time_advantage): 897, 0, 1000;
}
"""

SAMPLE_SEARCH_RS = """\
pub fn futility_margin(depth: i32) -> i32 {
    depth * 80
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn positive_margin() {
        assert!(futility_margin(2) > 0);
    }
}
"""


def _git(repo: Path, *args: str) -> str:
    env = {
        **os.environ,
        "GIT_CONFIG_GLOBAL": "/dev/null",
        "GIT_CONFIG_NOSYSTEM": "1",
        "GIT_AUTHOR_NAME": "Test",
        "GIT_AUTHOR_EMAIL": "test@example.com",
        "GIT_COMMITTER_NAME": "Test",
        "GIT_COMMITTER_EMAIL": "test@example.com",
    }
    completed = subprocess.run(
        ["git", "-C", str(repo), *args],
        check=True,
        capture_output=True,
        text=True,
        env=env,
    )
    return completed.stdout.strip()


def exhausted_omp_step():
    return {"stdout": json.dumps({
        "outcome": "exhausted", "reason": "no further candidates",
        "parent_proposal_id": None, "perspective": None, "claim": None, "diagnosis": None,
        "out_of_scope_ideas": None,
    })}


def fake_hachu_match_branch() -> str:
    return (
        "if 'elo' in args:\n"
        f"    sys.path.insert(0, {str(Path(__file__).resolve().parents[2])!r})\n"
        "    from scripts.loop.test_loop_phase6 import write_elo_match_dir\n"
        "    def arg(key): return args[args.index(key) + 1]\n"
        "    write_elo_match_dir(pathlib.Path(arg('--run-dir')), seed=int(arg('--seed')),\n"
        "        cand_commit=arg('--candidate').removeprefix('commit:'), eval_sha=eval_sha,\n"
        "        eval_file=arg('--candidate-option').removeprefix('EvalFile='),\n"
        "        hachu_bin=arg('--baseline').removeprefix('cecp:'))\n"
        "    sys.exit(0)\n"
    )


def _init_git_repo(root: Path) -> tuple[Path, str]:
    repo = root / "repo"
    repo.mkdir(parents=True)
    _git(repo, "init", "-b", "master")
    (repo / "crates/minase/src/search/alphabeta").mkdir(parents=True)
    (repo / "crates/minase/src/search/alphabeta/search.rs").write_text(SAMPLE_SEARCH_RS)
    (repo / "crates/minase/src/search/alphabeta/time.rs").write_text("pub fn budget() -> u64 { 100 }\n")
    (repo / "crates/minase/src/search/params.rs").write_text(SAMPLE_PARAMS_RS)
    (repo / "crates/minase/src/eval").mkdir(parents=True)
    (repo / "crates/minase/src/eval/nnue.rs").write_text("pub fn evaluate() -> i32 { 0 }\n")
    (repo / "scripts/bench").mkdir(parents=True)
    (repo / "scripts/bench/bench_compare.py").write_text("#!/usr/bin/env python3\nprint('bench')\n")
    (repo / "scripts/loop/kinds").mkdir(parents=True)
    strength_toml = Path(__file__).resolve().parent / "kinds" / "strength.toml"
    if strength_toml.exists():
        (repo / "scripts/loop/kinds/strength.toml").write_text(strength_toml.read_text())
    (repo / "scripts/loop/perspectives.md").write_text("1. 測定条件で発動するか。\n")
    (repo / ".cargo").mkdir()
    (repo / ".cargo/config.toml").write_text("[build]\n")
    _git(repo, "add", ".")
    _git(repo, "commit", "-m", "chore: initial commit")
    return repo, _git(repo, "rev-parse", "HEAD")


def _sample_manifest(
    *,
    eval_sha: str = "a" * 64,
    cand_sha: str | None = None,
    base_sha: str | None = None,
    cand_threads: int = 1,
    base_threads: int = 1,
    cand_hash: int = 256,
    base_hash: int = 256,
    seed: int = 20261223_000_000,
    concurrency: int = 17,
    cand_commit: str = "1" * 40,
    base_commit: str = "0" * 40,
) -> dict:
    return {
        "format_version": 9,
        "ponder": False,
        "candidate": {
            "identity": {
                "kind": "commit",
                "hash": cand_commit,
                "sha256": "c" * 64,
                "args": [],
                "working_directory": "/repo",
            },
            "limit": {"kind": "time", "base_ms": 10000, "increment_ms": 100, "byoyomi_ms": 0},
            "options": [["EvalFile", "/tmp/eval.bin"]],
            "network_sha256": eval_sha if cand_sha is None else (None if cand_sha == "NULL" else cand_sha),
        },
        "baseline": {
            "identity": {
                "kind": "commit",
                "hash": base_commit,
                "sha256": "b" * 64,
                "args": [],
                "working_directory": "/repo",
            },
            "limit": {"kind": "time", "base_ms": 10000, "increment_ms": 100, "byoyomi_ms": 0},
            "options": [["EvalFile", "/tmp/eval.bin"]],
            "network_sha256": eval_sha if base_sha is None else (None if base_sha == "NULL" else base_sha),
        },
        "rules_source": "JCSA",
        "canonical_rules": "lion-counter:protected+promotion:standard+repetition:fourfold-draw+exhaustion:standard",
        "mode": {"kind": "gsprt", "h0_elo": 0.0, "h1_elo": 10.0, "alpha": 0.05, "beta": 0.05},
        "seed": seed,
        "max_ply": 4096,
        "response_timeout_secs": 120,
        "engine_threads": {"candidate": cand_threads, "baseline": base_threads},
        "hash_mb": {"candidate": cand_hash, "baseline": base_hash},
        "concurrency": concurrency,
    }


def _make_game(
    *,
    candidate_color: str = "black",
    cand_cpu: int | None = 100_000_000,
    base_cpu: int | None = 100_000_000,
    cand_rss: int | None = 200_000_000,
    base_rss: int | None = 200_000_000,
    failure_side: str | None = None,
    failure_reason: str = "time_forfeit",
) -> dict:
    turns = []
    termination: dict = {"kind": "adjudicated_win", "winner": "black", "reason": "RoyalExtinction"}
    if failure_side is not None:
        turns.append(
            {
                "side": failure_side,
                "think_time_ns": 10_000_000,
                "evaluation": None,
                "stop_reason": None,
                "completed_time_ms": None,
                "ponder": None,
                "response": {"kind": "failure", "reason": failure_reason},
            }
        )
        termination = {"kind": "forfeit", "loser": failure_side, "reason": failure_reason}
    return {
        "candidate_color": candidate_color,
        "candidate_seed": 1,
        "baseline_seed": 2,
        "wall_time_ns": 200_000_000,
        "candidate_cpu_time_ns": cand_cpu,
        "baseline_cpu_time_ns": base_cpu,
        "candidate_peak_rss_bytes": cand_rss,
        "baseline_peak_rss_bytes": base_rss,
        "turns": turns,
        "termination": termination,
    }


class KindLoaderTests(unittest.TestCase):
    def test_strength_toml_loads_single_gate_contract(self):
        path = Path(__file__).resolve().parent / "kinds" / "strength.toml"
        definition = kinds.load_kind_file(path)
        self.assertEqual(definition.name, "strength")
        self.assertEqual(definition.strategy, "single_gate")
        self.assertEqual(definition.order, 1)
        self.assertEqual(set(definition.commit_types), {"feat", "fix"})
        self.assertEqual(set(definition.allowed_paths), {
            "crates/minase/src/search/alphabeta/",
            "crates/minase/src/search/params.rs",
        })
        self.assertEqual(set(definition.excluded_paths), {"crates/minase/src/search/alphabeta/time.rs"})
        self.assertEqual(set(definition.forbid_time_params_in), {"crates/minase/src/search/params.rs"})
        self.assertEqual(definition.settings["stc_max_pairs"], 3000)
        self.assertEqual(definition.settings["ltc_initial_max_pairs"], 100_000)
        self.assertEqual(definition.settings["max_resource_ratio"], 1.25)

    def test_load_kind_file_rejects_unknown_strategy_and_missing_required_fields(self):
        common = {
            "name": '"x"', "order": "1",
            "allowed_paths": '["crates/minase/src/search/alphabeta/"]',
            "excluded_paths": "[]", "forbid_time_params_in": "[]", "commit_types": '["feat"]',
        }
        gate = {
            "stc_max_pairs": "3000", "ltc_initial_max_pairs": "100000",
            "ltc_extend_step_pairs": "20000", "max_resource_ratio": "1.25",
        }
        bench = {"bench_rounds": "5", "max_parent_nps_width": "0.01"}

        def toml(values):
            return "\n".join(f"{key} = {value}" for key, value in values.items()) + "\n"

        with tempfile.TemporaryDirectory() as tmp:
            path = Path(tmp) / "kind.toml"
            path.write_text(toml(common | gate | {"strategy": '"unknown_gate"'}), encoding="utf-8")
            with self.assertRaises(kinds.KindConfigError):
                kinds.load_kind_file(path)

            for strategy, settings in (
                ("single_gate", gate),
                ("stacked_gate", gate | bench | {
                    "min_cumulative_nps_gain": "0.035", "min_remaining_gate_hours": "38",
                }),
                ("stacked_review", bench | {"max_kept_commits": "5", "min_baseline_nps_ratio": "0.99"}),
            ):
                fields = common | settings | {"strategy": json.dumps(strategy)}
                with self.subTest(strategy=strategy, missing=None):
                    path.write_text(toml(fields), encoding="utf-8")
                    self.assertEqual(kinds.load_kind_file(path).strategy, strategy)
                for key in fields:
                    with self.subTest(strategy=strategy, missing=key):
                        path.write_text(toml({k: v for k, v in fields.items() if k != key}), encoding="utf-8")
                        with self.assertRaises(kinds.KindConfigError):
                            kinds.load_kind_file(path)

    @staticmethod
    def single_gate_toml(name, order):
        return (
            f'name = "{name}"\norder = {order}\nstrategy = "single_gate"\n'
            'allowed_paths = ["crates/minase/src/search/alphabeta/"]\n'
            'excluded_paths = []\nforbid_time_params_in = []\n'
            'commit_types = ["feat"]\nstc_max_pairs = 3000\n'
            'ltc_initial_max_pairs = 100000\nltc_extend_step_pairs = 20000\nmax_resource_ratio = 1.25\n'
        )

    def test_load_kinds_dir_sorts_by_order_instead_of_name(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            (root / "a.toml").write_text(self.single_gate_toml("a", 2), encoding="utf-8")
            (root / "b.toml").write_text(self.single_gate_toml("b", 1), encoding="utf-8")
            self.assertEqual([k.name for k in kinds.load_kinds_dir(root)], ["b", "a"])

    def test_load_kinds_dir_rejects_duplicate_order(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            (root / "a.toml").write_text(self.single_gate_toml("a", 2), encoding="utf-8")
            (root / "dup.toml").write_text(self.single_gate_toml("dup", 2), encoding="utf-8")
            with self.assertRaises(kinds.KindConfigError):
                kinds.load_kinds_dir(root)

    def test_load_kind_file_rejects_misspelled_protection_key(self):
        with tempfile.TemporaryDirectory() as tmp:
            path = Path(tmp) / "typo.toml"
            path.write_text(
                self.single_gate_toml("typo", 9) + 'exclude_paths = ["crates/minase/src/search/alphabeta/time.rs"]\n',
                encoding="utf-8",
            )
            with self.assertRaises(kinds.KindConfigError):
                kinds.load_kind_file(path)


class DiffAndContentGuardUnitTests(unittest.TestCase):
    def test_check_commit_subject_enforces_conventional_commit_types(self):
        for valid in (
            "feat(search): tighten futility margin",
            "fix: prevent overflow in history update",
            "feat(alphabeta)!: adjust pruning threshold",
        ):
            with self.subTest(valid=valid):
                self.assertTrue(guards.check_commit_subject(valid, ("feat", "fix")).ok)

        for invalid in (
            "perf(search): cache pointer",
            "refactor: extract helper",
            "docs: update notes",
            "feat(search): ",
            "Merge branch 'master'",
            "random commit message",
        ):
            with self.subTest(invalid=invalid):
                verdict = guards.check_commit_subject(invalid, ("feat", "fix"))
                self.assertFalse(verdict.ok)
                self.assertIsNotNone(verdict.reason)

    def test_check_allowed_paths_accepts_whitelisted_and_rejects_excluded_or_outside(self):
        allowed = ("crates/minase/src/search/alphabeta/", "crates/minase/src/search/params.rs")
        excluded = ("crates/minase/src/search/alphabeta/time.rs",)

        self.assertTrue(
            guards.check_allowed_paths(
                ["crates/minase/src/search/alphabeta/search.rs", "crates/minase/src/search/params.rs"],
                allowed,
                excluded,
            ).ok
        )
        for bad in (
            ["crates/minase/src/search/alphabeta/time.rs"],
            ["crates/minase/src/eval/nnue.rs"],
            ["crates/minase/src/nn/mod.rs"],
            ["crates/minase-core/src/movegen/mod.rs"],
            ["Cargo.toml"],
            [".cargo/config.toml"],
            ["../crates/minase/src/search/params.rs"],
            ["/crates/minase/src/search/params.rs"],
            [],
        ):
            with self.subTest(bad=bad):
                verdict = guards.check_allowed_paths(bad, allowed, excluded)
                self.assertFalse(verdict.ok)

        permitted = "crates/minase/src/search/params.rs"
        for rejected in ("crates/minase/src/search/alphabeta/time.rs", "Cargo.toml"):
            for paths in ([permitted, rejected], [rejected, permitted]):
                with self.subTest(paths=paths):
                    verdict = guards.check_allowed_paths(paths, allowed, excluded)
                    self.assertFalse(verdict.ok, paths)
                    self.assertIn(rejected, verdict.reason or "")

    def test_check_time_params_untouched_allows_search_params_and_rejects_time_params(self):
        edited_search = SAMPLE_PARAMS_RS.replace("201, 100, 400", "215, 100, 400")
        self.assertTrue(
            guards.check_time_params_untouched(
                SAMPLE_PARAMS_RS,
                edited_search,
                ["    LmrDivisor(lmr_divisor): 215, 100, 400;"],
            ).ok
        )

        edited_time_val = SAMPLE_PARAMS_RS.replace("1351, 0, 5000", "1400, 0, 5000")
        self.assertFalse(
            guards.check_time_params_untouched(
                SAMPLE_PARAMS_RS,
                edited_time_val,
                ["    TimeFallingIteration(time_falling_iteration): 1400, 0, 5000;"],
            ).ok
        )

        added_time_param = SAMPLE_PARAMS_RS.replace(
            "}\n",
            "    TimeExtraFactor(time_extra_factor): 100, 0, 200;\n}\n",
        )
        self.assertFalse(
            guards.check_time_params_untouched(
                SAMPLE_PARAMS_RS,
                added_time_param,
                ["    TimeExtraFactor(time_extra_factor): 100, 0, 200;"],
            ).ok
        )

        deleted_time_param = SAMPLE_PARAMS_RS.replace(
            "    /// 残り時間差の時間係数。\n    TimeAdvantage(time_advantage): 897, 0, 1000;\n",
            "",
        )
        self.assertFalse(
            guards.check_time_params_untouched(SAMPLE_PARAMS_RS, deleted_time_param, []).ok
        )

    def test_check_added_lines_content_rejects_five_forbidden_capabilities(self):
        self.assertTrue(
            guards.check_added_lines_content(
                [
                    "let margin = depth.saturating_mul(85);",
                    "let prefs = 12; let internet_score = 3;",
                    "if static_eval - margin >= beta { return static_eval; }",
                ]
            ).ok
        )
        for forbidden_line in (
            'let _ = std::process::Command::new("sh").status();',
            'use std::process;',
            'let _ = Command::new("ls");',
            'use std::net::TcpStream;',
            'use std::net as network;',
            'let data = std::fs::read("/tmp/x")?;',
            'use std::fs;',
            'let f = File::open("a.txt")?;',
            'const BYTES: &[u8] = include_bytes!("weights.bin");',
            'const TEXT: &str = include_str!("table.txt");',
            'include!("generated_table.rs");',
            '#[path = "../../harness/mod.rs"] mod escape;',
            'std::thread::spawn(|| {});',
            'use std::thread;',
            'use std::{fs as f, thread as t};',
            'thread::Builder::new().spawn(|| {})?;',
        ):
            with self.subTest(line=forbidden_line):
                verdict = guards.check_added_lines_content([forbidden_line])
                self.assertFalse(verdict.ok)
                self.assertIsNotNone(verdict.reason)

    def test_detect_existing_test_modification_distinguishes_prod_and_test_edits(self):
        prod_only = {
            "crates/minase/src/search/alphabeta/search.rs": guards.FileDiff(
                path="crates/minase/src/search/alphabeta/search.rs",
                old_path=None,
                status="M",
                old_text=SAMPLE_SEARCH_RS,
                new_text=SAMPLE_SEARCH_RS.replace("depth * 80", "depth * 90"),
                added_lines=("    depth * 90",),
                removed_line_numbers=(2,),
            )
        }
        self.assertFalse(guards.detect_existing_test_modification(prod_only))

        edited_cfg_test = {
            "crates/minase/src/search/alphabeta/search.rs": guards.FileDiff(
                path="crates/minase/src/search/alphabeta/search.rs",
                old_path=None,
                status="M",
                old_text=SAMPLE_SEARCH_RS,
                new_text=SAMPLE_SEARCH_RS.replace("futility_margin(2) > 0", "futility_margin(2) >= 0"),
                added_lines=("        assert!(futility_margin(2) >= 0);",),
                removed_line_numbers=(11,),
            )
        }
        self.assertTrue(guards.detect_existing_test_modification(edited_cfg_test))

        edited_tests_rs = {
            "crates/minase/src/search/alphabeta/tests.rs": guards.FileDiff(
                path="crates/minase/src/search/alphabeta/tests.rs",
                old_path=None,
                status="M",
                old_text="#[test]\nfn a() {}\n",
                new_text="#[test]\nfn b() {}\n",
                added_lines=("fn b() {}",),
                removed_line_numbers=(2,),
            )
        }
        self.assertTrue(guards.detect_existing_test_modification(edited_tests_rs))

        deleted_mod_decl = {
            "crates/minase/src/search/alphabeta/mod.rs": guards.FileDiff(
                path="crates/minase/src/search/alphabeta/mod.rs",
                old_path=None,
                status="M",
                old_text="pub mod search;\n#[cfg(test)]\npub(crate) mod tests;\n",
                new_text="pub mod search;\n",
                added_lines=(),
                removed_line_numbers=(2, 3),
            )
        }
        self.assertTrue(guards.detect_existing_test_modification(deleted_mod_decl))


class ResourceGuardUnitTests(unittest.TestCase):
    def test_check_manifest_resources_detects_threads_hash_and_network_mismatches(self):
        sha = "d" * 64
        self.assertTrue(
            guards.check_manifest_resources(
                _sample_manifest(eval_sha=sha, cand_threads=1, base_threads=1, cand_hash=256, base_hash=256),
                expected_threads=1,
                expected_hash_mb=256,
                expected_eval_sha256=sha,
            ).ok
        )
        for side_expected, bad_manifest in (
            ("candidate", _sample_manifest(eval_sha=sha, cand_threads=2, base_threads=1)),
            ("baseline", _sample_manifest(eval_sha=sha, cand_threads=1, base_threads=2)),
            ("candidate", _sample_manifest(eval_sha=sha, cand_hash=512, base_hash=256)),
            ("baseline", _sample_manifest(eval_sha=sha, cand_hash=256, base_hash=128)),
            ("candidate", _sample_manifest(eval_sha=sha, cand_sha="e" * 64)),
            ("baseline", _sample_manifest(eval_sha=sha, base_sha="e" * 64)),
            ("candidate", _sample_manifest(eval_sha=sha, cand_sha="NULL")),
        ):
            with self.subTest(bad_manifest=bad_manifest["engine_threads"]):
                verdict = guards.check_manifest_resources(
                    bad_manifest,
                    expected_threads=1,
                    expected_hash_mb=256,
                    expected_eval_sha256=sha,
                )
                self.assertFalse(verdict.ok)
                self.assertEqual(verdict.side, side_expected)

        # Optional commit hash verification detects candidate/baseline commit mismatch in manifest.json
        self.assertTrue(
            guards.check_manifest_resources(
                _sample_manifest(eval_sha=sha, cand_commit="1" * 40, base_commit="0" * 40),
                expected_threads=1,
                expected_hash_mb=256,
                expected_eval_sha256=sha,
                expected_candidate_commit="1" * 40,
                expected_baseline_commit="0" * 40,
            ).ok
        )
        bad_commit_verdict = guards.check_manifest_resources(
            _sample_manifest(eval_sha=sha, cand_commit="9" * 40, base_commit="0" * 40),
            expected_threads=1,
            expected_hash_mb=256,
            expected_eval_sha256=sha,
            expected_candidate_commit="1" * 40,
            expected_baseline_commit="0" * 40,
        )
        self.assertFalse(bad_commit_verdict.ok)
        self.assertIsNone(bad_commit_verdict.side)

    def test_check_post_match_resource_ratios_boundary_1_25(self):
        at_boundary = [
            _make_game(cand_cpu=125_000_000, base_cpu=100_000_000, cand_rss=250_000_000, base_rss=200_000_000)
            for _ in range(3)
        ]
        res_exact = guards.check_post_match_resource_ratios(at_boundary, max_ratio=1.25)
        self.assertTrue(res_exact.ok)
        self.assertFalse(res_exact.exceeded)
        self.assertAlmostEqual(res_exact.cpu_ratio or 0.0, 1.25)
        self.assertAlmostEqual(res_exact.rss_ratio or 0.0, 1.25)

        cpu_over = [
            _make_game(cand_cpu=125_001_000, base_cpu=100_000_000, cand_rss=200_000_000, base_rss=200_000_000)
            for _ in range(3)
        ]
        res_cpu = guards.check_post_match_resource_ratios(cpu_over, max_ratio=1.25)
        self.assertTrue(res_cpu.ok)
        self.assertTrue(res_cpu.exceeded)

        rss_over = [
            _make_game(cand_cpu=100_000_000, base_cpu=100_000_000, cand_rss=250_001_000, base_rss=200_000_000)
            for _ in range(3)
        ]
        res_rss = guards.check_post_match_resource_ratios(rss_over, max_ratio=1.25)
        self.assertTrue(res_rss.ok)
        self.assertTrue(res_rss.exceeded)

        missing = [_make_game(cand_cpu=None, base_cpu=100_000_000)]
        self.assertFalse(guards.check_post_match_resource_ratios(missing, max_ratio=1.25).ok)

        # Asymmetric games: median(cand)=101, median(base)=51 -> ratio of medians ~1.98 > 1.25,
        # whereas median of per-game ratios [1, 1, 2, 1] would wrongly be 1.0!
        asymmetric = [
            _make_game(cand_cpu=1, base_cpu=1, cand_rss=100, base_rss=100),
            _make_game(cand_cpu=2, base_cpu=2, cand_rss=100, base_rss=100),
            _make_game(cand_cpu=200, base_cpu=100, cand_rss=100, base_rss=100),
            _make_game(cand_cpu=500, base_cpu=500, cand_rss=100, base_rss=100),
        ]
        res_asym = guards.check_post_match_resource_ratios(asymmetric, max_ratio=1.25)
        self.assertTrue(res_asym.ok)
        self.assertTrue(res_asym.exceeded)
        self.assertAlmostEqual(res_asym.cpu_ratio or 0.0, 101.0 / 51.0)


class MatchParsingAndStagedGateUnitTests(unittest.TestCase):
    def test_parse_gsprt_stdout_parses_final_summary_and_rejects_truncated_output(self):
        stdout = (
            "seed: 20261223000000\n"
            "statistics: valid_pairs=10 pentanomial=[1, 2, 4, 2, 1] llr=0.0000000000 decision=pending\n"
            "summary: mode=gsprt pairs=412 valid_pairs=410 discarded_pairs=2\n"
            "pentanomial: [35, 80, 150, 95, 50]\n"
            "llr: 2.9512345678\n"
            "decision: H1\n"
            "engine_failures: illegal_moves=0 crashes=0 timeouts=0 time_forfeits=0 rejected_moves=0\n"
            "elapsed: 1842.500000 s\n"
        )
        parsed = match_exec.parse_gsprt_stdout(stdout)
        self.assertIsNotNone(parsed)
        assert parsed is not None
        self.assertEqual(parsed.seed, 20261223000000)
        self.assertEqual(parsed.pairs, 412)
        self.assertEqual(parsed.valid_pairs, 410)
        self.assertEqual(parsed.discarded_pairs, 2)
        self.assertEqual(parsed.pentanomial, (35, 80, 150, 95, 50))
        self.assertAlmostEqual(parsed.llr, 2.9512345678)
        self.assertEqual(parsed.decision, "H1")
        self.assertEqual(parsed.failures.total, 0)

        truncated = (
            "seed: 20261223000000\n"
            "statistics: valid_pairs=10 pentanomial=[1, 2, 4, 2, 1] llr=0.1000000000 decision=pending\n"
        )
        self.assertIsNone(match_exec.parse_gsprt_stdout(truncated))

    def test_inspect_match_records_attributes_failures_by_candidate_color(self):
        with tempfile.TemporaryDirectory() as tmp:
            run_dir = Path(tmp) / "match-stc"
            (run_dir / "pairs").mkdir(parents=True)
            (run_dir / "manifest.json").write_text(json.dumps(_sample_manifest()))
            (run_dir / "summary.json").write_text(
                json.dumps({"active_wall_time_ns": 3_600_000_000_000, "interrupted": False, "invocation_active": False})
            )
            (run_dir / "invocations.json").write_text(
                json.dumps(
                    [
                        {
                            "runner": {"version": "0.1.0", "sha256": "f" * 64},
                            "cpu": {
                                "model": "Test CPU",
                                "physical_cores": 20,
                                "logical_cores": 28,
                                "physical_memory_bytes": 68_719_476_736,
                            },
                            "target_pairs": 3000,
                        }
                    ]
                )
            )
            # Pair 1: candidate=black forfeits on time in game 0; baseline=black crashes in game 1 (candidate_color=white)
            pair1 = {
                "pair_number": 1,
                "pair_seed": 11,
                "opening": {"seed": 11, "moves": []},
                "category": 2,
                "games": [
                    _make_game(candidate_color="black", failure_side="black", failure_reason="time_forfeit"),
                    _make_game(candidate_color="white", failure_side="black", failure_reason="crash"),
                ],
            }
            pair2 = {
                "pair_number": 2,
                "pair_seed": 12,
                "opening": {"seed": 12, "moves": []},
                "category": None,
                "games": [_make_game(candidate_color="black"), _make_game(candidate_color="white")],
            }
            (run_dir / "pairs/00000000000000000001.json").write_text(json.dumps(pair1))
            (run_dir / "pairs/00000000000000000002.json").write_text(json.dumps(pair2))

            inspection = match_exec.inspect_match_records(run_dir)
            self.assertEqual(inspection.completed_pairs, 2)
            self.assertEqual(inspection.discarded_pairs, 1)
            self.assertEqual(inspection.candidate_failures.time_forfeits, 1)
            self.assertEqual(inspection.candidate_failures.crashes, 0)
            self.assertEqual(inspection.baseline_failures.crashes, 1)
            self.assertEqual(inspection.baseline_failures.time_forfeits, 0)
            self.assertAlmostEqual(inspection.active_wall_time_seconds, 3600.0)

            # Non-contiguous trailing pair (1 and 3, gap at 2):
            # - integrated_pairs=None (interrupted mid-run) succeeds
            # - integrated_pairs=1 succeeds AND attributes faults in trailing pair 3
            # - integrated_pairs=2 fails because pair 2 in 1..=2 is missing
            (run_dir / "pairs/00000000000000000002.json").unlink()
            pair3 = {
                "pair_number": 3,
                "pair_seed": 13,
                "opening": {"seed": 13, "moves": []},
                "category": 4,
                "games": [
                    _make_game(candidate_color="black"),
                    _make_game(candidate_color="white", failure_side="white", failure_reason="timeout"),
                ],
            }
            (run_dir / "pairs/00000000000000000003.json").write_text(json.dumps(pair3))

            mid_insp = match_exec.inspect_match_records(run_dir, integrated_pairs=None)
            self.assertEqual(mid_insp.completed_pairs, 2)
            fin_insp = match_exec.inspect_match_records(run_dir, integrated_pairs=1)
            self.assertEqual(fin_insp.integrated_pentanomial, (0, 0, 1, 0, 0))
            self.assertEqual(fin_insp.candidate_failures.timeouts, 1)
            with self.assertRaises(ValueError):
                match_exec.inspect_match_records(run_dir, integrated_pairs=2)

    def test_evaluate_faults_distinguishes_first_match_and_subsequent_matches(self):
        self.assertEqual(
            match_exec.evaluate_faults(is_first_match_in_run=True, candidate_faults=0, baseline_faults=0),
            match_exec.FaultAction.NONE,
        )
        self.assertEqual(
            match_exec.evaluate_faults(is_first_match_in_run=True, candidate_faults=1, baseline_faults=0),
            match_exec.FaultAction.NEEDS_INVESTIGATION,
        )
        self.assertEqual(
            match_exec.evaluate_faults(is_first_match_in_run=True, candidate_faults=0, baseline_faults=1),
            match_exec.FaultAction.NEEDS_INVESTIGATION,
        )
        self.assertEqual(
            match_exec.evaluate_faults(is_first_match_in_run=False, candidate_faults=1, baseline_faults=0),
            match_exec.FaultAction.REJECT_CANDIDATE,
        )
        self.assertEqual(
            match_exec.evaluate_faults(is_first_match_in_run=False, candidate_faults=2, baseline_faults=1),
            match_exec.FaultAction.NEEDS_INVESTIGATION,
        )
        self.assertEqual(
            match_exec.evaluate_faults(is_first_match_in_run=False, candidate_faults=0, baseline_faults=1),
            match_exec.FaultAction.NEEDS_INVESTIGATION,
        )

    def test_decide_staged_gate_covers_stc_and_ltc_boundaries(self):
        def summary(decision: str, llr: float, pairs: int = 3000, failures: int = 0) -> match_exec.GsprtSummary:
            return match_exec.GsprtSummary(
                seed=1,
                pairs=pairs,
                valid_pairs=pairs,
                discarded_pairs=0,
                pentanomial=(100, 700, 1400, 700, 100),
                llr=llr,
                decision=decision,
                failures=match_exec.FailureBreakdown(time_forfeits=failures),
                elapsed_seconds=100.0,
            )

        # STC boundaries: H1, H0, and 3000-pair pending with LLR < 0, == 0, > 0, plus interrupted < 3000
        self.assertEqual(
            match_exec.decide_staged_gate(
                stage="stc",
                summary=summary("H1", 2.95, pairs=800),
                is_first_match_in_run=False,
                candidate_faults=0,
                baseline_faults=0,
            ).action,
            match_exec.GateAction.ADVANCE_TO_LTC,
        )
        self.assertEqual(
            match_exec.decide_staged_gate(
                stage="stc",
                summary=summary("H0", -2.95, pairs=800),
                is_first_match_in_run=False,
                candidate_faults=0,
                baseline_faults=0,
            ).action,
            match_exec.GateAction.REJECT,
        )
        self.assertEqual(
            match_exec.decide_staged_gate(
                stage="stc",
                summary=summary("pending", -1e-9, pairs=3000),
                is_first_match_in_run=False,
                candidate_faults=0,
                baseline_faults=0,
            ).action,
            match_exec.GateAction.REJECT,
        )
        self.assertEqual(
            match_exec.decide_staged_gate(
                stage="stc",
                summary=summary("pending", 0.0, pairs=3000),
                is_first_match_in_run=False,
                candidate_faults=0,
                baseline_faults=0,
            ).action,
            match_exec.GateAction.ADVANCE_TO_LTC,
        )
        self.assertEqual(
            match_exec.decide_staged_gate(
                stage="stc",
                summary=summary("pending", 1e-9, pairs=3000),
                is_first_match_in_run=False,
                candidate_faults=0,
                baseline_faults=0,
            ).action,
            match_exec.GateAction.ADVANCE_TO_LTC,
        )
        self.assertEqual(
            match_exec.decide_staged_gate(
                stage="stc",
                summary=summary("pending", 0.5, pairs=2999),
                is_first_match_in_run=False,
                candidate_faults=0,
                baseline_faults=0,
            ).action,
            match_exec.GateAction.RESUME_SAME_DIR,
        )

        # LTC outcomes: H1 clean, H1 with candidate fault, H1 with resource/test hold, H0, 3rd consecutive H0, pending at max pairs
        self.assertEqual(
            match_exec.decide_staged_gate(
                stage="ltc",
                summary=summary("H1", 2.96, pairs=1500),
                is_first_match_in_run=False,
                candidate_faults=0,
                baseline_faults=0,
            ).action,
            match_exec.GateAction.ADOPT,
        )
        self.assertEqual(
            match_exec.decide_staged_gate(
                stage="ltc",
                summary=summary("H1", 3.10, pairs=1500, failures=1),
                is_first_match_in_run=False,
                candidate_faults=1,
                baseline_faults=0,
            ).action,
            match_exec.GateAction.REJECT,
        )
        self.assertEqual(
            match_exec.decide_staged_gate(
                stage="ltc",
                summary=summary("H1", 2.96, pairs=1500),
                is_first_match_in_run=False,
                candidate_faults=0,
                baseline_faults=0,
                resource_ratio_exceeded=True,
            ).action,
            match_exec.GateAction.HOLD_FOR_USER,
        )
        self.assertEqual(
            match_exec.decide_staged_gate(
                stage="ltc",
                summary=summary("H1", 2.96, pairs=1500),
                is_first_match_in_run=False,
                candidate_faults=0,
                baseline_faults=0,
                modifies_existing_tests=True,
            ).action,
            match_exec.GateAction.HOLD_FOR_USER,
        )
        self.assertEqual(
            match_exec.decide_staged_gate(
                stage="ltc",
                summary=summary("H0", -2.96, pairs=1500),
                is_first_match_in_run=False,
                candidate_faults=0,
                baseline_faults=0,
                consecutive_ltc_h0_before=1,
            ).action,
            match_exec.GateAction.REJECT,
        )
        self.assertEqual(
            match_exec.decide_staged_gate(
                stage="ltc",
                summary=summary("H0", -2.96, pairs=1500),
                is_first_match_in_run=False,
                candidate_faults=0,
                baseline_faults=0,
                consecutive_ltc_h0_before=2,
            ).action,
            match_exec.GateAction.NEEDS_INVESTIGATION,
        )
        extended = match_exec.decide_staged_gate(
            stage="ltc",
            summary=summary("pending", 1.2, pairs=100_000),
            is_first_match_in_run=False,
            candidate_faults=0,
            baseline_faults=0,
            current_target_pairs=100_000,
            ltc_extend_step_pairs=20_000,
        )
        self.assertEqual(extended.action, match_exec.GateAction.EXTEND_LTC_PAIRS)
        self.assertEqual(extended.next_target_pairs, 120_000)

    def test_concurrency_reserves_three_cores_and_rejects_no_capacity(self):
        self.assertEqual(match_exec.compute_loop_concurrency(physical_cores=20), 17)
        with self.assertRaises(ValueError):
            match_exec.compute_loop_concurrency(physical_cores=3)

    def test_external_measurement_ignores_own_pid_or_run_directory(self):
        own_dir = Path("/repo/data/loop/r1/matches/p0001-stc")
        own_command = f"/repo/data/loop/r1/bin/minase match run --run-dir {own_dir}"
        other_command = "/repo/target/release/minase match run --run-dir /repo/data/matches/other-stc"
        for label, entries, expected in (
            ("own measurement", [(101, own_command)], False),
            ("owned PID only", [(101, other_command)], False),
            ("owned directory only", [(202, own_command)], False),
            ("own and external", [(101, own_command), (202, other_command)], True),
        ):
            with self.subTest(label=label):
                self.assertEqual(
                    match_exec.has_external_measurement_running(entries, own_pids={101}, own_run_dir=own_dir),
                    expected,
                )

    def test_measurement_markdown_records_engines_and_sprt_results_in_separate_sections(self):
        with tempfile.TemporaryDirectory() as tmp:
            run_dir = Path(tmp) / "m"
            pair_dir = run_dir / "pairs"
            pair_dir.mkdir(parents=True)
            for number, category, games in (
                (1, 2, [_make_game(), _make_game(candidate_color="white")]),
                (2, None, [_make_game(failure_side="black"), _make_game(
                    candidate_color="white", failure_side="black", failure_reason="rejected_move",
                )]),
                (3, None, [_make_game(failure_side="white", failure_reason="rejected_move"),
                          _make_game(candidate_color="white")]),
            ):
                (pair_dir / f"{number:020d}.json").write_text(
                    json.dumps({"pair_number": number, "category": category, "games": games}),
                )
            (run_dir / "manifest.json").write_text(json.dumps(_sample_manifest(cand_sha="b" * 64)))
            (run_dir / "summary.json").write_text(
                json.dumps({"active_wall_time_ns": 1_500_000_000, "interrupted": False, "invocation_active": False})
            )
            (run_dir / "invocations.json").write_text(
                json.dumps(
                    [
                        {
                            "runner": {"version": "0.1.0", "sha256": "f" * 64},
                            "cpu": {
                                "model": "Intel Core i7",
                                "physical_cores": 20,
                                "logical_cores": 28,
                                "physical_memory_bytes": 68_719_476_736,
                            },
                            "target_pairs": 3000,
                        }
                    ]
                )
            )
            inspection = match_exec.inspect_match_records(run_dir)
            gsprt = match_exec.GsprtSummary(
                seed=20261223_000_000,
                pairs=3,
                valid_pairs=1,
                discarded_pairs=2,
                pentanomial=(0, 0, 1, 0, 0),
                llr=2.95,
                decision="H1",
                failures=match_exec.FailureBreakdown(time_forfeits=1, rejected_moves=2),
                elapsed_seconds=1.0,
            )
            md = match_exec.render_measurement_markdown(
                title="p0001 STC",
                purpose="改良案p0001のSTC選別。",
                command_line="minase match run --seed 20261223000000 ...",
                gsprt=gsprt,
                inspection=inspection,
                conclusion="STCをH1で通過した。",
            )
            sections = {}
            for section in md.split("\n## ")[1:]:
                heading, _, body = section.partition("\n")
                sections[heading] = body.strip()
            self.assertEqual(set(sections), {"目的", "コマンドライン", "エンジン", "環境", "結果", "結論"})
            self.assertIn("--seed 20261223000000", sections["コマンドライン"])
            engines = json.loads(sections["エンジン"].split("\n", 1)[1].rsplit("\n", 1)[0])
            self.assertEqual(
                {role: (engine["identity"]["hash"], engine["network_sha256"]) for role, engine in engines.items()},
                {"candidate": ("1" * 40, "b" * 64), "baseline": ("0" * 40, "a" * 64)},
            )
            result = dict(line.split(": ", 1) for line in sections["結果"].splitlines()[1:-1])
            self.assertEqual(
                {key: result.get(key) for key in ("seed", "pentanomial", "llr", "decision", "active wall time")},
                {
                    "seed": "20261223000000", "pentanomial": "[0, 0, 1, 0, 0]",
                    "llr": "2.95", "decision": "H1", "active wall time": "1.5 s",
                },
            )
            self.assertEqual(result.get("pairs"), "3, valid_pairs: 1, discarded_pairs: 2")
            self.assertEqual(
                dict(item.split("=") for item in result["engine_failures"].split(", ")),
                {"illegal_moves": "0", "crashes": "0", "timeouts": "0", "time_forfeits": "1", "rejected_moves": "2"},
            )


class LedgerAndSharedLedgerTests(unittest.TestCase):
    def test_run_ledger_round_trip_and_tamper_detection(self):
        with tempfile.TemporaryDirectory() as tmp:
            path = Path(tmp) / "ledger.jsonl"
            rl = ledger.RunLedger(path)
            self.assertEqual(rl.next_proposal_id(), "p0001")
            rl.append(
                {
                    "event_type": "proposal_registered",
                    "proposal_id": "p0001",
                    "parent_proposal_id": None,
                    "kind": "strength",
                    "perspective": "1",
                    "claim": "improve futility",
                    "diagnosis": {"condition": "bench depth 9", "observed": "hits=1420", "reason": "active"},
                    "baseline_commit": "0" * 40,
                    "proposal_commit": "1" * 40,
                    "stage": "queued",
                    "status": "pending",
                    "match_run_dir": None,
                    "verdict": None,
                    "reason": None,
                    "workstation_seconds": 0.0,
                    "cost_usd": 0.0,
                }
            )
            self.assertEqual(rl.next_proposal_id(), "p0002")
            digest = rl.sha256()
            rl.verify_unchanged(digest)

            # Re-open from disk and check round-trip
            rl_reloaded = ledger.RunLedger(path)
            state = rl_reloaded.derive_state()
            self.assertIn("p0001", state.proposals)
            self.assertEqual(state.proposals["p0001"].claim, "improve futility")

            # Tamper with file as an external session would
            path.write_text(path.read_text() + '{"event_type":"injected"}\n')
            with self.assertRaises(ledger.LedgerTamperedError):
                rl.verify_unchanged(digest)

    def test_two_consecutive_session_failures_disable_kind_after_success_resets_streak(self):
        with tempfile.TemporaryDirectory() as tmp:
            run_ledger = ledger.RunLedger(Path(tmp) / "ledger.jsonl")
            for outcome, disabled in (("failed", False), ("submit", False), ("failed", False), ("failed", True)):
                with self.subTest(outcome=outcome, disabled=disabled):
                    run_ledger.append({"event_type": "session_finished", "kind": "strength", "outcome": outcome})
                    self.assertEqual("strength" in run_ledger.derive_state().disabled_kinds, disabled)

    def test_kind_enabled_clears_disabled_kind_and_resets_failure_streak(self):
        with tempfile.TemporaryDirectory() as tmp:
            run_ledger = ledger.RunLedger(Path(tmp) / "ledger.jsonl")
            run_ledger.append({"event_type": "session_finished", "kind": "training", "outcome": "failed"})
            run_ledger.append({"event_type": "session_finished", "kind": "training", "outcome": "failed"})
            run_ledger.append({"event_type": "session_finished", "kind": "strength", "outcome": "exhausted"})
            run_ledger.append({"event_type": "kind_completed", "kind": "speed", "decision": "done"})
            self.assertIn("training", run_ledger.derive_state().disabled_kinds)

            run_ledger.append({"event_type": "kind_enabled", "kind": "training"})
            enabled_state = run_ledger.derive_state()
            self.assertNotIn("training", enabled_state.disabled_kinds)
            self.assertIn("strength", enabled_state.exhausted_kinds)
            self.assertIn("speed", enabled_state.completed_kinds)

            # Failure streak must reset so a single subsequent failure does not immediately re-disable.
            run_ledger.append({"event_type": "session_finished", "kind": "training", "outcome": "failed"})
            self.assertNotIn("training", run_ledger.derive_state().disabled_kinds)
            run_ledger.append({"event_type": "session_finished", "kind": "training", "outcome": "failed"})
            self.assertIn("training", run_ledger.derive_state().disabled_kinds)

    def test_kind_enabled_rejects_missing_empty_or_non_string_kind(self):
        for bad_event in (
            {"event_type": "kind_enabled"},
            {"event_type": "kind_enabled", "kind": ""},
            {"event_type": "kind_enabled", "kind": 123},
            {"event_type": "kind_enabled", "kind": None},
        ):
            with self.subTest(bad_event=bad_event):
                with tempfile.TemporaryDirectory() as tmp:
                    run_ledger = ledger.RunLedger(Path(tmp) / "ledger.jsonl")
                    run_ledger.append(bad_event)
                    with self.assertRaises(ledger.LedgerError):
                        run_ledger.derive_state()

    def test_shared_ledger_allocates_disjoint_seed_intervals_after_reload(self):
        with tempfile.TemporaryDirectory() as tmp:
            shared = ledger.SharedLedger(Path(tmp) / "shared-ledger.jsonl")
            s1 = shared.allocate_seed("run1", "p0001-stc", span=1_000_000, initial_base=10_000_000)
            s2 = shared.allocate_seed("run1", "p0001-ltc", span=1_000_000, initial_base=10_000_000)
            self.assertEqual(s1, 10_000_000)
            self.assertEqual(s2, 11_000_000)

            # Reloading from disk preserves allocated seed intervals
            shared2 = ledger.SharedLedger(Path(tmp) / "shared-ledger.jsonl")
            s3 = shared2.allocate_seed("run2", "p0001-stc", span=1_000_000, initial_base=10_000_000)
            self.assertEqual(s3, 12_000_000)

    def test_shared_ledger_allows_unmeasured_resubmissions_but_limits_measured_lineages(self):
        with tempfile.TemporaryDirectory() as tmp:
            shared2 = ledger.SharedLedger(Path(tmp) / "shared-ledger.jsonl")
            self.assertTrue(
                shared2.check_submission_allowed(patch_id="patch_precheck", parent_proposal_id=None, diagnosis=None).ok
            )
            self.assertTrue(
                shared2.check_submission_allowed(
                    patch_id="patch_precheck",
                    parent_proposal_id="run1:p0001",
                    diagnosis=None,
                    registered_parents={"run1:p0001": None},
                ).ok
            )

            # Start STC on run1:p0001 -> duplicate patch_id is now rejected
            shared2.record_measurement_started(
                run_name="run1",
                proposal_id="p0001",
                parent_proposal_id=None,
                patch_id="patch_a",
                stage="stc",
            )
            self.assertFalse(
                shared2.check_submission_allowed(patch_id="patch_a", parent_proposal_id=None, diagnosis=None).ok
            )

            # STC rejection allows up to 2 retries in the same lineage ONLY with numerical diagnosis
            shared2.record_proposal_outcome(run_name="run1", proposal_id="p0001", stage="stc", outcome="H0")
            no_num_diag = ledger.Diagnosis(
                condition="bench",
                observed="guard excluded too many nodes",
                reason="formula exclusion guard was overly strict",
            )
            self.assertFalse(
                shared2.check_submission_allowed(
                    patch_id="patch_a_r1",
                    parent_proposal_id="run1:p0001",
                    diagnosis=no_num_diag,
                ).ok
            )
            num_diag = ledger.Diagnosis(
                condition="bench depth 9",
                observed="excluded 94.2% of eligible nodes (1884/2000)",
                reason="exclusion condition triggered on non-check nodes; relaxing restores 31.5% activation",
            )
            self.assertTrue(
                shared2.check_submission_allowed(
                    patch_id="patch_a_r1",
                    parent_proposal_id="run1:p0001",
                    diagnosis=num_diag,
                ).ok
            )
            shared2.record_measurement_started(
                run_name="run1",
                proposal_id="p0002",
                parent_proposal_id="run1:p0001",
                patch_id="patch_a_r1",
                stage="stc",
            )
            shared2.record_proposal_outcome(run_name="run1", proposal_id="p0002", stage="stc", outcome="H0")

            # 2nd retry allowed
            self.assertTrue(
                shared2.check_submission_allowed(
                    patch_id="patch_a_r2",
                    parent_proposal_id="run1:p0002",
                    diagnosis=num_diag,
                ).ok
            )
            shared2.record_measurement_started(
                run_name="run1",
                proposal_id="p0003",
                parent_proposal_id="run1:p0002",
                patch_id="patch_a_r2",
                stage="stc",
            )
            shared2.record_proposal_outcome(run_name="run1", proposal_id="p0003", stage="stc", outcome="H0")

            # 3rd retry in the same lineage must be rejected (both chained AND sibling-branched from p0001!)
            self.assertFalse(
                shared2.check_submission_allowed(
                    patch_id="patch_a_r3",
                    parent_proposal_id="run1:p0003",
                    diagnosis=num_diag,
                ).ok
            )
            self.assertFalse(
                shared2.check_submission_allowed(
                    patch_id="patch_a_sibling3",
                    parent_proposal_id="run1:p0001",
                    diagnosis=num_diag,
                ).ok
            )

            # Unknown parent proposal ID must be rejected
            self.assertFalse(
                shared2.check_submission_allowed(
                    patch_id="patch_unknown_parent",
                    parent_proposal_id="run1:p9999",
                    diagnosis=num_diag,
                ).ok
            )

            # Once a proposal enters LTC, 0 retries are allowed in that lineage
            shared2.record_measurement_started(
                run_name="run1",
                proposal_id="p0010",
                parent_proposal_id=None,
                patch_id="patch_ltc",
                stage="stc",
            )
            shared2.record_measurement_started(
                run_name="run1",
                proposal_id="p0010",
                parent_proposal_id=None,
                patch_id="patch_ltc",
                stage="ltc",
            )
            self.assertEqual(
                shared2.record_proposal_outcome(run_name="run1", proposal_id="p0010", stage="ltc", outcome="H0"),
                1,
            )
            self.assertFalse(
                shared2.check_submission_allowed(
                    patch_id="patch_ltc_retry",
                    parent_proposal_id="run1:p0010",
                    diagnosis=num_diag,
                ).ok
            )

    def test_shared_ledger_counts_consecutive_ltc_rejections_across_runs_but_ignores_audits(self):
        with tempfile.TemporaryDirectory() as tmp:
            path = Path(tmp) / "shared-ledger.jsonl"
            shared2 = ledger.SharedLedger(path)
            for count, proposal_id in enumerate(("p0010", "p0011"), start=1):
                self.assertEqual(
                    shared2.record_proposal_outcome(
                        run_name="run1", proposal_id=proposal_id, stage="ltc", outcome="H0",
                    ),
                    count,
                )
            self.assertEqual(
                shared2.record_proposal_outcome(
                    run_name="run1",
                    proposal_id="audit",
                    stage="ltc",
                    outcome="H0",
                    is_overall_audit=True,
                ),
                2,
            )
            self.assertEqual(
                shared2.record_proposal_outcome(run_name="run1", proposal_id="p0012", stage="ltc", outcome="H1"),
                0,
            )
            for idx, pid in enumerate(("p0013", "p0014", "p0015"), start=1):
                self.assertEqual(
                    shared2.record_proposal_outcome(run_name="run2", proposal_id=pid, stage="ltc", outcome="H0"),
                    idx,
                )
            self.assertEqual(shared2.consecutive_ltc_h0(), 3)

            self.assertEqual(
                shared2.record_proposal_outcome(run_name="run2", proposal_id="p0016", stage="ltc", outcome="H1"),
                0,
            )
            for count, proposal_id in enumerate(("p0017", "p0018"), start=1):
                self.assertEqual(
                    shared2.record_proposal_outcome(
                        run_name="run2", proposal_id=proposal_id, stage="ltc", outcome="H0",
                    ),
                    count,
                )
            self.assertEqual(
                ledger.SharedLedger(path).record_proposal_outcome(
                    run_name="run3", proposal_id="p0001", stage="ltc", outcome="H0",
                ),
                3,
            )

    def test_shared_ledger_vast_budget_cap_exact_boundary_and_idempotent_settlement(self):
        with tempfile.TemporaryDirectory() as tmp:
            shared = ledger.SharedLedger(Path(tmp) / "shared-ledger.jsonl")
            # Shared 100 USD cap minus 85 USD external RL-3 spent leaves 15 USD even though run_budget_usd is 30 USD
            avail = shared.available_vast_budget(
                run_name="run1",
                run_budget_usd=30.0,
                external_rl3_spent_usd=85.0,
            )
            self.assertAlmostEqual(avail, 15.0)

            with self.assertRaises(ledger.BudgetExceededError):
                shared.reserve_vast_budget(
                    reservation_id="res-too-big",
                    run_name="run1",
                    amount_usd=15.01,
                    run_budget_usd=30.0,
                    external_rl3_spent_usd=85.0,
                )

            # Exact boundary reservation (15.00 USD) succeeds and is idempotent on crash retry
            shared.reserve_vast_budget(
                reservation_id="res-1",
                run_name="run1",
                amount_usd=15.0,
                run_budget_usd=30.0,
                external_rl3_spent_usd=85.0,
            )
            shared.reserve_vast_budget(
                reservation_id="res-1",
                run_name="run1",
                amount_usd=15.0,
                run_budget_usd=30.0,
                external_rl3_spent_usd=85.0,
            )
            self.assertAlmostEqual(
                shared.available_vast_budget(run_name="run1", run_budget_usd=30.0, external_rl3_spent_usd=85.0),
                0.0,
            )

            # Idempotent settlement replaces 15.0 reservation with 6.25 actual spend without double charging
            shared.settle_vast_budget(reservation_id="res-1", run_name="run1", actual_cost_usd=6.25)
            shared.settle_vast_budget(reservation_id="res-1", run_name="run1", actual_cost_usd=6.25)
            self.assertAlmostEqual(
                shared.available_vast_budget(run_name="run1", run_budget_usd=30.0, external_rl3_spent_usd=85.0),
                8.75,
            )


class GitDiffExtractionTests(unittest.TestCase):
    def test_inspect_proposal_commit_handles_rename_delete_merge_and_two_commits(self):
        with tempfile.TemporaryDirectory() as tmp:
            repo, base = _init_git_repo(Path(tmp))

            # 0-commit submission (proposal == parent) rejected
            self.assertFalse(guards.inspect_proposal_commit(repo, base, base).ok)

            # Rename out of allowed path records BOTH old and new paths
            _git(repo, "checkout", "-b", "rename-branch", base)
            _git(
                repo,
                "mv",
                "crates/minase/src/search/alphabeta/search.rs",
                "crates/minase/src/eval/renamed_search.rs",
            )
            _git(repo, "commit", "-m", "feat(search): move search file")
            rename_commit = _git(repo, "rev-parse", "HEAD")
            rename_info = guards.inspect_proposal_commit(repo, base, rename_commit)
            self.assertTrue(rename_info.ok)
            self.assertIn("crates/minase/src/search/alphabeta/search.rs", rename_info.touched_paths)
            self.assertIn("crates/minase/src/eval/renamed_search.rs", rename_info.touched_paths)

            # Deletion records deleted path
            _git(repo, "checkout", "-b", "delete-branch", base)
            _git(repo, "rm", "crates/minase/src/eval/nnue.rs")
            _git(repo, "commit", "-m", "feat: remove eval file")
            delete_commit = _git(repo, "rev-parse", "HEAD")
            delete_info = guards.inspect_proposal_commit(repo, base, delete_commit)
            self.assertTrue(delete_info.ok)
            self.assertIn("crates/minase/src/eval/nnue.rs", delete_info.touched_paths)

            # 2-commit ahead submission rejected
            _git(repo, "checkout", "-b", "two-commits", base)
            target = repo / "crates/minase/src/search/alphabeta/search.rs"
            target.write_text(SAMPLE_SEARCH_RS.replace("80", "85"))
            _git(repo, "add", "crates/minase/src/search/alphabeta/search.rs")
            _git(repo, "commit", "-m", "feat(search): step 1")
            target.write_text(SAMPLE_SEARCH_RS.replace("80", "90"))
            _git(repo, "add", "crates/minase/src/search/alphabeta/search.rs")
            _git(repo, "commit", "-m", "feat(search): step 2")
            two_head = _git(repo, "rev-parse", "HEAD")
            self.assertFalse(guards.inspect_proposal_commit(repo, base, two_head).ok)

            # Merge commit (2 parents) rejected
            _git(repo, "checkout", "-b", "merge-side", base)
            (repo / "crates/minase/src/search/alphabeta/extra.rs").write_text("pub const X: i32 = 1;\n")
            _git(repo, "add", "crates/minase/src/search/alphabeta/extra.rs")
            _git(repo, "commit", "-m", "feat(search): side")
            side_commit = _git(repo, "rev-parse", "HEAD")
            _git(repo, "checkout", "-b", "merge-main", base)
            _git(repo, "merge", "--no-ff", "-m", "feat(search): merge side", side_commit)
            merge_commit = _git(repo, "rev-parse", "HEAD")
            self.assertFalse(guards.inspect_proposal_commit(repo, base, merge_commit).ok)

            # Insertion-only edit inside existing #[cfg(test)] block is detected via git diff inspection
            _git(repo, "checkout", "-b", "insert-in-test", base)
            (repo / "crates/minase/src/search/alphabeta/search.rs").write_text(
                SAMPLE_SEARCH_RS.replace(
                    "    fn positive_margin() {\n",
                    "    fn positive_margin() {\n        return;\n",
                )
            )
            _git(repo, "add", "crates/minase/src/search/alphabeta/search.rs")
            _git(repo, "commit", "-m", "feat(search): sneak early return into existing test")
            insert_test_commit = _git(repo, "rev-parse", "HEAD")
            insert_info = guards.inspect_proposal_commit(repo, base, insert_test_commit)
            self.assertTrue(insert_info.ok)
            self.assertTrue(guards.detect_existing_test_modification(insert_info.files))

            # Non-UTF8 binary file in diff is cleanly rejected (ok=False) instead of raising UnicodeDecodeError
            _git(repo, "checkout", "-b", "binary-diff", base)
            (repo / "crates/minase/src/search/alphabeta/blob.bin").write_bytes(b"\xff\xfe\xfd\x00")
            _git(repo, "add", "crates/minase/src/search/alphabeta/blob.bin")
            _git(repo, "commit", "-m", "feat(search): add non-utf8 blob")
            bin_commit = _git(repo, "rev-parse", "HEAD")
            self.assertFalse(guards.inspect_proposal_commit(repo, base, bin_commit).ok)

            # Symlink (mode 120000) in diff is cleanly rejected (ok=False)
            _git(repo, "checkout", "-b", "symlink-diff", base)
            (repo / "crates/minase/src/search/alphabeta/link.rs").symlink_to("../params.rs")
            _git(repo, "add", "crates/minase/src/search/alphabeta/link.rs")
            _git(repo, "commit", "-m", "feat(search): add symlink")
            sym_commit = _git(repo, "rev-parse", "HEAD")
            self.assertFalse(guards.inspect_proposal_commit(repo, base, sym_commit).ok)


class RunnerIntegrationFakeCommandTests(unittest.TestCase):
    def _setup_fake_env(self, root: Path) -> tuple[Path, str, Path, dict[str, str]]:
        repo, base = _init_git_repo(root)
        bin_dir = root / "fake-bin"
        bin_dir.mkdir()
        eval_file = root / "eval.bin"
        eval_file.write_bytes(b"fixed-eval-weights")
        eval_sha = hashlib.sha256(eval_file.read_bytes()).hexdigest()
        sysfs_cpus = root / "cpu_core_cpus"
        sysfs_cpus.write_text("0-15\n")
        state_file = root / "fake_state.json"
        state_file.write_text(json.dumps({"calls": [], "interrupt_first_stc": False}))

        # Fake `compute`: transparent wrapper recording invocation and exec'ing target command
        compute_bin = bin_dir / "compute"
        compute_bin.write_text(
            f"#!{sys.executable}\n"
            "import json, os, sys\n"
            f"st = {str(state_file)!r}\n"
            "data = json.loads(open(st).read())\n"
            "data['calls'].append(['compute', *sys.argv[1:]])\n"
            "open(st, 'w').write(json.dumps(data))\n"
            "args = sys.argv[1:]\n"
            "if args and args[0] == '--': args = args[1:]\n"
            "os.execvp(args[0], args)\n"
        )
        compute_bin.chmod(0o755)

        # Fake `minase` binary built by fake `cargo build`
        fake_minase_template = root / "fake_minase.py"
        fake_minase_template.write_text(
            f"#!{sys.executable}\n"
            "import json, os, pathlib, sys\n"
            f"st_path = pathlib.Path({str(state_file)!r})\n"
            f"eval_sha = {eval_sha!r}\n"
            "data = json.loads(st_path.read_text())\n"
            "data['calls'].append(['minase', *sys.argv[1:]])\n"
            "st_path.write_text(json.dumps(data))\n"
            "args = sys.argv[1:]\n"
            "if args == ['--protocol', 'usi']:\n"
            "    _ = sys.stdin.read()\n"
            "    print('id name minase')\n"
            "    print('option name Threads type spin default 1 min 1 max 256')\n"
            "    print('option name USI_Hash type spin default 256 min 1 max 131072')\n"
            "    print('usiok')\n"
            "    sys.exit(0)\n"
            "assert args[:2] == ['match', 'run'], args\n"
            + fake_hachu_match_branch()
            + "is_resume = '--resume' in args\n"
            "run_dir = pathlib.Path(args[args.index('--resume' if is_resume else '--run-dir') + 1])\n"
            "pairs_dir = run_dir / 'pairs'\n"
            "pairs_dir.mkdir(parents=True, exist_ok=True)\n"
            "manifest_path = run_dir / 'manifest.json'\n"
            "if not is_resume:\n"
            "    seed = int(args[args.index('--seed') + 1])\n"
            "    cand = args[args.index('--candidate') + 1].removeprefix('commit:')\n"
            "    base = args[args.index('--baseline') + 1].removeprefix('commit:')\n"
            "    conc = int(args[args.index('--concurrency') + 1]) if '--concurrency' in args else 17\n"
            "    manifest = {\n"
            "        'format_version': 9, 'ponder': False,\n"
            "        'candidate': {'identity': {'kind': 'commit', 'hash': cand, 'sha256': 'c'*64, 'args': [], 'working_directory': str(os.getcwd())},\n"
            "                      'limit': {'kind': 'time', 'base_ms': 10000, 'increment_ms': 100, 'byoyomi_ms': 0},\n"
            "                      'options': [['EvalFile', 'eval.bin']], 'network_sha256': eval_sha},\n"
            "        'baseline': {'identity': {'kind': 'commit', 'hash': base, 'sha256': 'b'*64, 'args': [], 'working_directory': str(os.getcwd())},\n"
            "                     'limit': {'kind': 'time', 'base_ms': 10000, 'increment_ms': 100, 'byoyomi_ms': 0},\n"
            "                     'options': [['EvalFile', 'eval.bin']], 'network_sha256': eval_sha},\n"
            "        'rules_source': 'JCSA', 'canonical_rules': 'lion-counter:protected+promotion:standard+repetition:fourfold-draw+exhaustion:standard',\n"
            "        'mode': {'kind': 'gsprt', 'h0_elo': 0.0, 'h1_elo': 10.0, 'alpha': 0.05, 'beta': 0.05},\n"
            "        'seed': seed, 'max_ply': 4096, 'response_timeout_secs': 120,\n"
            "        'engine_threads': {'candidate': 1, 'baseline': 1},\n"
            "        'hash_mb': {'candidate': 256, 'baseline': 256}, 'concurrency': conc,\n"
            "    }\n"
            "    manifest_path.write_text(json.dumps(manifest))\n"
            "else:\n"
            "    manifest = json.loads(manifest_path.read_text())\n"
            "    seed = manifest['seed']\n"
            "inv_path = run_dir / 'invocations.json'\n"
            "invs = json.loads(inv_path.read_text()) if inv_path.exists() else []\n"
            "invs.append({'runner': {'version': '0.1.0', 'sha256': 'f'*64},\n"
            "             'cpu': {'model': 'FakeCPU', 'physical_cores': 20, 'logical_cores': 28, 'physical_memory_bytes': 64000000000},\n"
            "             'target_pairs': 3000})\n"
            "inv_path.write_text(json.dumps(invs))\n"
            "pair_file = pairs_dir / '00000000000000000001.json'\n"
            "game = {'candidate_color': 'black', 'candidate_seed': 1, 'baseline_seed': 2, 'wall_time_ns': 1000000,\n"
            "        'candidate_cpu_time_ns': 1000000, 'baseline_cpu_time_ns': 1000000,\n"
            "        'candidate_peak_rss_bytes': 10000000, 'baseline_peak_rss_bytes': 10000000,\n"
            "        'turns': [], 'termination': {'kind': 'adjudicated_win', 'winner': 'black', 'reason': 'RoyalExtinction'}}\n"
            "fault_during_match = data.get('wait_for_runner_stop') and data.get('write_fault_pair_mid_run') and not is_resume\n"
            "if not pair_file.exists() and not fault_during_match:\n"
            "    pair_file.write_text(json.dumps({'pair_number': 1, 'pair_seed': 1, 'opening': {'seed': 1, 'moves': []}, 'category': 4, 'games': [game, {**game, 'candidate_color': 'white'}]}))\n"
            "# Also save a non-contiguous trailing pair 3 (gap at 2, as real concurrent GSPRT workers produce!)\n"
            "trailing_pair = pairs_dir / '00000000000000000003.json'\n"
            "if not trailing_pair.exists():\n"
            "    trailing_pair.write_text(json.dumps({'pair_number': 3, 'pair_seed': 3, 'opening': {'seed': 3, 'moves': []}, 'category': 2, 'games': [game, {**game, 'candidate_color': 'white'}]}))\n"
            "prev_interrupted = False\n"
            "if (run_dir / 'summary.json').exists():\n"
            "    prev_s = json.loads((run_dir / 'summary.json').read_text())\n"
            "    prev_interrupted = bool(prev_s.get('interrupted') or prev_s.get('invocation_active'))\n"
            "if data.get('interrupt_first_stc') and not is_resume:\n"
            "    data['interrupt_first_stc'] = False\n"
            "    st_path.write_text(json.dumps(data))\n"
            "    (run_dir.parent.parent / 'STOP').write_text('stop\\n')\n"
            "    (run_dir / 'summary.json').write_text(json.dumps({'active_wall_time_ns': 500000000, 'interrupted': True, 'invocation_active': True}))\n"
            "    print(f'seed: {seed}')\n"
            "    sys.exit(130)\n"
            "(run_dir / 'summary.json').write_text(json.dumps({'active_wall_time_ns': 2000000000, 'interrupted': prev_interrupted, 'invocation_active': False}))\n"
            "if data.get('mismatch_stdout_pairs'):\n"
            "    print(f'seed: {seed}')\n"
            "    print('summary: mode=gsprt pairs=1 valid_pairs=1 discarded_pairs=0')\n"
            "    print('pentanomial: [1, 0, 0, 0, 0]')\n"
            "    print('llr: -2.9800000000')\n"
            "    print('decision: H0')\n"
            "    print('engine_failures: illegal_moves=0 crashes=0 timeouts=0 time_forfeits=0 rejected_moves=0')\n"
            "    print('elapsed: 2.000000 s')\n"
            "    sys.exit(0)\n"
            "if data.get('stc_cap_negative_llr') and '--each' in args and 'time=10000+100' in args:\n"
            "    data['stc_cap_negative_llr'] = False\n"
            "    st_path.write_text(json.dumps(data))\n"
            "    pair_file.write_text(json.dumps({'pair_number': 1, 'pair_seed': 1, 'opening': {'seed': 1, 'moves': []}, 'category': 1, 'games': [game, {**game, 'candidate_color': 'white'}]}))\n"
            "    print(f'seed: {seed}')\n"
            "    print('summary: mode=gsprt pairs=1 valid_pairs=1 discarded_pairs=0')\n"
            "    print('pentanomial: [0, 1, 0, 0, 0]')\n"
            "    print('llr: -0.2500000000')\n"
            "    print('decision: pending')\n"
            "    print('engine_failures: illegal_moves=0 crashes=0 timeouts=0 time_forfeits=0 rejected_moves=0')\n"
            "    print('elapsed: 2.000000 s')\n"
            "    sys.exit(0)\n"
            "if data.get('wait_for_runner_stop') and not is_resume:\n"
            "    import signal, subprocess\n"
            "    data['wait_for_runner_stop'] = False\n"
            "    st_path.write_text(json.dumps(data))\n"
            "    (run_dir / 'summary.json').write_text(json.dumps({'active_wall_time_ns': 100000000, 'interrupted': False, 'invocation_active': True}))\n"
            "    if data.get('trigger_stop_marker_from_child'):\n"
            "        (run_dir.parent.parent / 'STOP').write_text('stop\\n')\n"
            "    signal.alarm(10)\n"
            "    if data.get('record_budget_stop') or fault_during_match:\n"
            "        def interrupted(sig, _frame):\n"
            "            (run_dir / 'received-signal').write_text(signal.Signals(sig).name)\n"
            "            sys.exit(130)\n"
            "        signal.signal(signal.SIGINT, interrupted)\n"
            "    if fault_during_match:\n"
            "        bad_game = {**game, 'termination': {'kind': 'forfeit', 'loser': 'black', 'reason': 'time_forfeit'}}\n"
            "        pending = pair_file.with_suffix('.tmp')\n"
            "        pending.write_text(json.dumps({'pair_number': 1, 'pair_seed': 1, 'opening': {'seed': 1, 'moves': []}, 'category': 2, 'games': [bad_game, {**game, 'candidate_color': 'white'}]}))\n"
            "        pending.replace(pair_file)\n"
            "    if data.get('spawn_match_child'):\n"
            "        descendant = subprocess.Popen([sys.executable, '-c', 'import signal; signal.alarm(15); signal.pause()'],\n"
            "                                      stdin=subprocess.DEVNULL, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)\n"
            "        (run_dir / 'grandchild.pid').write_text(str(descendant.pid))\n"
            "    ready = run_dir / 'child.pid.tmp'\n"
            "    ready.write_text(str(os.getpid()))\n"
            "    ready.replace(run_dir / 'child.pid')\n"
            "    if 'match_ready_socket' in data:\n"
            "        import socket\n"
            "        with socket.socket(socket.AF_UNIX, socket.SOCK_DGRAM) as ready_socket:\n"
            "            ready_socket.sendto(b'ready', data['match_ready_socket'])\n"
            "    print(f'seed: {seed}', flush=True)\n"
            "    signal.pause()\n"
            "print(f'seed: {seed}')\n"
            "print('summary: mode=gsprt pairs=1 valid_pairs=1 discarded_pairs=0')\n"
            "print('pentanomial: [0, 0, 0, 0, 1]')\n"
            "print('llr: 2.9800000000')\n"
            "print('decision: H1')\n"
            "rejected_moves = int(bool(data.get('mismatch_stdout_failures')))\n"
            "print(f'engine_failures: illegal_moves=0 crashes=0 timeouts=0 time_forfeits=0 rejected_moves={rejected_moves}')\n"
            "print('elapsed: 2.000000 s')\n"
        )
        fake_minase_template.chmod(0o755)

        # Fake `cargo` handling `build`, `fmt`, `nextest`, `doc`, `test`, `--version`
        cargo_bin = bin_dir / "cargo"
        cargo_bin.write_text(
            f"#!{sys.executable}\n"
            "import json, os, pathlib, shutil, sys\n"
            f"st_path = pathlib.Path({str(state_file)!r})\n"
            f"tpl = pathlib.Path({str(fake_minase_template)!r})\n"
            "data = json.loads(st_path.read_text())\n"
            "data['calls'].append(['cargo', *sys.argv[1:]])\n"
            "st_path.write_text(json.dumps(data))\n"
            "args = sys.argv[1:]\n"
            "if args and args[0] == 'build':\n"
            "    target_dir = pathlib.Path(os.environ.get('CARGO_TARGET_DIR', 'target'))\n"
            "    if '--target-dir' in args:\n"
            "        target_dir = pathlib.Path(args[args.index('--target-dir') + 1])\n"
            "    profile = 'release' if '--release' in args else 'debug'\n"
            "    out = target_dir / profile / 'minase'\n"
            "    out.parent.mkdir(parents=True, exist_ok=True)\n"
            "    shutil.copy2(tpl, out)\n"
            "    out.chmod(0o755)\n"
            "sys.exit(0)\n"
        )
        cargo_bin.chmod(0o755)

        for simple_tool in ("cargo-nextest", "hachu", "clock-python", "systemctl", "taskset"):
            p = bin_dir / simple_tool
            p.write_text(f"#!{sys.executable}\nimport sys\nsys.exit(0)\n")
            p.chmod(0o755)

        scope = bin_dir / "systemd-run"
        scope.write_text(
            f"#!{sys.executable}\n"
            "import os, sys\n"
            "argv = sys.argv[sys.argv.index('--') + 1:]\n"
            "os.execvp(argv[0], argv)\n"
        )
        scope.chmod(0o755)
        omp = bin_dir / "omp"
        omp.write_text(
            f"#!{sys.executable}\n"
            "import json, pathlib, sys\n"
            f"state = pathlib.Path({str(state_file)!r})\n"
            "data = json.loads(state.read_text())\n"
            "data['calls'].append(['omp', *sys.argv[1:]])\n"
            "queue = data.get('omp_queue', [])\n"
            "step = queue.pop(0) if queue else None\n"
            "state.write_text(json.dumps(data))\n"
            "assert step is not None, 'unexpected omp session'\n"
            "sdir = pathlib.Path(sys.argv[sys.argv.index('--session-dir') + 1])\n"
            "(sdir / 'session.jsonl').write_text(json.dumps({'type': 'message',"
            " 'message': {'role': 'assistant', 'usage': {'cost': {'total': 0.1}}}}) + '\\n')\n"
            "print(step['stdout'])\n"
        )
        omp.chmod(0o755)

        ps_bin = bin_dir / "ps"
        ps_bin.write_text(
            f"#!{sys.executable}\n"
            "import os\n"
            "print(f'{os.getpid()} python3 loop.py')\n"
        )
        ps_bin.chmod(0o755)

        lscpu_bin = bin_dir / "lscpu"
        lscpu_bin.write_text(
            f"#!{sys.executable}\n"
            "for i in range(20):\n"
            "    print(f'0,{i}')\n"
        )
        lscpu_bin.chmod(0o755)

        # Minimal CI scripts in temp repo so pre-match and pre-merge check commands succeed
        (repo / "scripts/ci").mkdir(parents=True)
        for py_script in (
            "check_clock_exceptions.py",
            "check_workflow_tests.py",
            "check_engine_launches.py",
            "check_cfg_test.py",
        ):
            p = repo / "scripts/ci" / py_script
            p.write_text("#!/usr/bin/env python3\nimport sys\nsys.exit(0)\n")
            p.chmod(0o755)
        for sh_script in ("run_feature_only_tests.sh", "check_msrv.sh"):
            p = repo / "scripts/ci" / sh_script
            p.write_text("#!/usr/bin/env bash\nexit 0\n")
            p.chmod(0o755)

        _git(repo, "add", "scripts/ci")
        _git(repo, "commit", "-m", "chore: add ci stubs")
        base = _git(repo, "rev-parse", "HEAD")

        meta = {
            "eval_file": str(eval_file),
            "hachu_bin": str(bin_dir / "hachu"),
            "clock_python": str(bin_dir / "clock-python"),
            "sysfs_cpus": str(sysfs_cpus),
            "state_file": str(state_file),
            "bin_dir": str(bin_dir),
        }
        return repo, base, root / "data-loop", meta

    @contextmanager
    def _started_strength_run(self, root, name, *, session_budget="5"):
        repo, base, data_loop, meta = self._setup_fake_env(root)
        old_path = os.environ["PATH"]
        os.environ["PATH"] = meta["bin_dir"] + os.pathsep + old_path
        try:
            self.assertEqual(loop.main([
                "start", "--name", name, "--deadline", "2099-01-01T00:00:00+00:00",
                "--workstation-budget-hours", "10", "--kind-limit", "strength=5", "--bench-cpu", "2",
                "--colab-budget-cu", "0", "--vast-budget-usd", "0", "--external-rl3-spent-usd", "0", "--session-budget-usd", session_budget,
                "--eval-file", meta["eval_file"], "--hachu-bin", meta["hachu_bin"],
                "--repo-root", str(repo), "--data-loop-dir", str(data_loop),
                "--clock-python", meta["clock_python"], "--sysfs-cpus-path", meta["sysfs_cpus"],
            ]), 0)
            yield runner.LoopRunner.load(repo_root=repo, data_loop_dir=data_loop, name=name), repo, base, meta
        finally:
            os.environ["PATH"] = old_path

    def test_exclusive_lock_blocks_second_holder(self):
        with tempfile.TemporaryDirectory() as tmp:
            data_loop = Path(tmp) / "data-loop"
            with runner.acquire_loop_lock(data_loop):
                with self.assertRaises(runner.LoopLockError):
                    with runner.acquire_loop_lock(data_loop):
                        pass

    def test_validate_performance_cpu_checks_sysfs_ranges(self):
        with tempfile.TemporaryDirectory() as tmp:
            cpus = Path(tmp) / "cpus"
            cpus.write_text("0-7,12,14-15\n")
            runner.validate_performance_cpu(0, sysfs_cpus_path=cpus)
            runner.validate_performance_cpu(7, sysfs_cpus_path=cpus)
            runner.validate_performance_cpu(12, sysfs_cpus_path=cpus)
            runner.validate_performance_cpu(15, sysfs_cpus_path=cpus)
            for e_core in (8, 13, 16, -1):
                with self.assertRaises(ValueError):
                    runner.validate_performance_cpu(e_core, sysfs_cpus_path=cpus)

    def test_start_with_positive_vast_budget_requires_notify_command(self):
        self.check_start_rejection(vast_budget="20", dirty_cargo=False, diagnostic="--notify-cmd")

    def test_start_rejects_uncommitted_cargo_changes(self):
        self.check_start_rejection(vast_budget="0", dirty_cargo=True, diagnostic=".cargo/")

    def check_start_rejection(self, *, vast_budget, dirty_cargo, diagnostic):
        with tempfile.TemporaryDirectory() as tmp:
            repo, _, data_loop, meta = self._setup_fake_env(Path(tmp))
            old_path = os.environ["PATH"]
            os.environ["PATH"] = meta["bin_dir"] + os.pathsep + old_path
            try:
                args = [
                    "start", "--name", "rejected", "--deadline", "2099-01-01T00:00:00+00:00",
                    "--workstation-budget-hours", "10", "--bench-cpu", "2",
                    "--colab-budget-cu", "0",
                    "--vast-budget-usd", vast_budget, "--external-rl3-spent-usd", "0",
                    "--session-budget-usd", "5", "--eval-file", meta["eval_file"],
                    "--hachu-bin", meta["hachu_bin"], "--repo-root", str(repo),
                    "--data-loop-dir", str(data_loop), "--clock-python", meta["clock_python"],
                    "--sysfs-cpus-path", meta["sysfs_cpus"],
                ]
                branches = _git(repo, "branch", "--list")
                cargo_config = repo / ".cargo/config.toml"
                clean_config = cargo_config.read_bytes()
                if dirty_cargo:
                    cargo_config.write_text("[build]\nrustflags = []\n")
                with redirect_stderr(io.StringIO()) as stderr, redirect_stdout(io.StringIO()):
                    code = loop.main(args)
                self.assertNotEqual(code, 0, stderr.getvalue())
                self.assertIn(diagnostic, stderr.getvalue())
                self.assertFalse((data_loop / "rejected").exists())
                self.assertEqual(_git(repo, "branch", "--list"), branches)
                if dirty_cargo:
                    cargo_config.write_bytes(clean_config)
                else:
                    zero_dir = repo / "tools/train/zero"
                    ort_lib = zero_dir / ".runtime/ort/libonnxruntime.so"
                    ort_lib.parent.mkdir(parents=True, exist_ok=True)
                    ort_lib.write_bytes(b"fake-ort")
                    ld_dirs = [zero_dir / f".venv/{name}" for name in ("trt", "cu13", "cudnn")]
                    for directory in ld_dirs:
                        directory.mkdir(parents=True, exist_ok=True)
                    (zero_dir / "env.sh").write_text(
                        f'export ORT_DYLIB_PATH="{ort_lib}"\n'
                        f'export LD_LIBRARY_PATH="{":".join(map(str, ld_dirs))}"\n',
                        encoding="utf-8",
                    )
                    args += ["--notify-cmd", meta["hachu_bin"]]
                with redirect_stderr(io.StringIO()) as stderr, redirect_stdout(io.StringIO()):
                    code = loop.main(args)
                self.assertEqual(code, 0, stderr.getvalue())
                self.assertTrue((data_loop / "rejected" / "config.json").is_file())
                self.assertEqual(_git(repo, "rev-parse", "refs/heads/loop/rejected"), _git(repo, "rev-parse", "HEAD"))
            finally:
                os.environ["PATH"] = old_path

    def test_out_of_path_commit_and_mismatched_harness_checksum_stop_before_match(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            repo, base, data_loop, meta = self._setup_fake_env(root)
            old_path = os.environ["PATH"]
            os.environ["PATH"] = meta["bin_dir"] + os.pathsep + old_path
            try:
                self.assertEqual(
                    loop.main(
                        [
                            "start",
                            "--name",
                            "r-guard",
                            "--deadline",
                            "2099-01-01T00:00:00+00:00",
                            "--workstation-budget-hours",
                            "10",
                            "--kind-limit",
                            "strength=5",
                            "--bench-cpu",
                            "2",
                            "--colab-budget-cu",
                            "0",
                            "--vast-budget-usd",
                            "0",
                            "--external-rl3-spent-usd",
                            "0",
                            "--session-budget-usd",
                            "5",
                            "--eval-file",
                            meta["eval_file"],
                            "--hachu-bin",
                            meta["hachu_bin"],
                            "--repo-root",
                            str(repo),
                            "--data-loop-dir",
                            str(data_loop),
                            "--clock-python",
                            meta["clock_python"],
                            "--sysfs-cpus-path",
                            meta["sysfs_cpus"],
                        ]
                    ),
                    0,
                )

                # 1. Out-of-path commit -> rejected before match, reason in ledger, minase never called
                _git(repo, "checkout", "-b", "bad-path", base)
                (repo / "crates/minase/src/eval/nnue.rs").write_text("pub fn evaluate() -> i32 { 42 }\n")
                _git(repo, "add", "crates/minase/src/eval/nnue.rs")
                _git(repo, "commit", "-m", "feat(eval): touch disallowed path")
                bad_commit = _git(repo, "rev-parse", "HEAD")
                _git(repo, "checkout", "master")

                lr = runner.LoopRunner.load(repo_root=repo, data_loop_dir=data_loop, name="r-guard")
                pid_bad = lr.enqueue_prepared_proposal(
                    kind="strength",
                    proposal_commit=bad_commit,
                    perspective="1",
                    claim="disallowed edit",
                    diagnosis=ledger.Diagnosis(condition="bench", observed="100", reason="test"),
                )
                lr.run(max_proposals=1)
                st = lr.run_ledger.derive_state()
                self.assertEqual(st.proposals[pid_bad].status, "rejected")
                self.assertIn("crates/minase/src/eval/nnue.rs", st.proposals[pid_bad].reason or "")
                calls = json.loads(Path(meta["state_file"]).read_text())["calls"]
                self.assertIn(["minase", "--protocol", "usi"], calls)
                self.assertFalse(any(c[:3] == ["minase", "match", "run"] for c in calls))

                # 2. Tamper with pinned minase binary -> checksum mismatch refuses match & sets needs_investigation
                _git(repo, "checkout", "-b", "good-cand", base)
                (repo / "crates/minase/src/search/alphabeta/search.rs").write_text(
                    SAMPLE_SEARCH_RS.replace("80", "85")
                )
                _git(repo, "add", "crates/minase/src/search/alphabeta/search.rs")
                _git(repo, "commit", "-m", "feat(search): adjust futility margin")
                good_commit = _git(repo, "rev-parse", "HEAD")
                _git(repo, "checkout", "master")

                lr.enqueue_prepared_proposal(
                    kind="strength",
                    proposal_commit=good_commit,
                    perspective="1",
                    claim="valid edit",
                    diagnosis=ledger.Diagnosis(condition="bench", observed="250", reason="active"),
                )
                pinned_bin = data_loop / "r-guard" / "bin" / "minase"
                pinned_bin.write_bytes(pinned_bin.read_bytes() + b"\n# tampered\n")

                lr.run(max_proposals=1)
                st2 = lr.run_ledger.derive_state()
                self.assertEqual(st2.run_status, "needs_investigation")
                events = lr.run_ledger.read_events()
                stop = [event for event in events if event["event_type"] == "run_status"][-1]
                self.assertEqual(stop["status"], "needs_investigation")
                self.assertIn("pinned minase SHA-256", stop.get("reason", ""))
                self.assertEqual(st2.pending_match_intents, {})
                self.assertNotIn("intent_match_start", [event["event_type"] for event in events])
                self.assertEqual(list((pinned_bin.parent.parent / "matches").glob("*")), [])
                calls_after = json.loads(Path(meta["state_file"]).read_text())["calls"]
                self.assertFalse(any(c[:3] == ["minase", "match", "run"] for c in calls_after))
            finally:
                os.environ["PATH"] = old_path

    def test_stop_marker_resumes_same_dir_and_seed_then_adopts_after_extend(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            repo, base, data_loop, meta = self._setup_fake_env(root)
            state_path = Path(meta["state_file"])
            data = json.loads(state_path.read_text())
            data["interrupt_first_stc"] = True
            state_path.write_text(json.dumps(data))

            old_path = os.environ["PATH"]
            os.environ["PATH"] = meta["bin_dir"] + os.pathsep + old_path
            try:
                self.assertEqual(
                    loop.main(
                        [
                            "start",
                            "--name",
                            "r-flow",
                            "--deadline",
                            "2099-01-01T00:00:00+00:00",
                            "--workstation-budget-hours",
                            "10",
                            "--kind-limit",
                            "strength=5",
                            "--bench-cpu",
                            "2",
                            "--colab-budget-cu",
                            "0",
                            "--vast-budget-usd",
                            "0",
                            "--external-rl3-spent-usd",
                            "0",
                            "--session-budget-usd",
                            "5",
                            "--eval-file",
                            meta["eval_file"],
                            "--hachu-bin",
                            meta["hachu_bin"],
                            "--repo-root",
                            str(repo),
                            "--data-loop-dir",
                            str(data_loop),
                            "--clock-python",
                            meta["clock_python"],
                            "--sysfs-cpus-path",
                            meta["sysfs_cpus"],
                        ]
                    ),
                    0,
                )
                _git(repo, "checkout", "-b", "cand-1", base)
                (repo / "crates/minase/src/search/alphabeta/search.rs").write_text(
                    SAMPLE_SEARCH_RS.replace("80", "88")
                )
                _git(repo, "add", "crates/minase/src/search/alphabeta/search.rs")
                _git(repo, "commit", "-m", "feat(search): tune futility factor")
                cand1 = _git(repo, "rev-parse", "HEAD")
                _git(repo, "checkout", "master")

                lr = runner.LoopRunner.load(repo_root=repo, data_loop_dir=data_loop, name="r-flow")
                pid = lr.enqueue_prepared_proposal(
                    kind="strength",
                    proposal_commit=cand1,
                    perspective="1",
                    claim="tune futility",
                    diagnosis=ledger.Diagnosis(condition="bench", observed="512", reason="active"),
                )

                # First run gets interrupted during STC when STOP file appears
                lr.run()
                st_mid = lr.run_ledger.derive_state()
                self.assertEqual(st_mid.run_status, "interrupted")
                self.assertEqual(st_mid.proposals[pid].stage, "stc")
                stc_dir = st_mid.proposals[pid].match_run_dir
                stc_seed = st_mid.proposals[pid].stc_seed
                self.assertIsNotNone(stc_dir)
                self.assertIsNotNone(stc_seed)
                match_dir = Path(stc_dir)
                manifest_before = json.loads((match_dir / "manifest.json").read_text())
                # Valid JSON whitespace distinguishes a saved pair from a freshly generated copy.
                first_pair = match_dir / "pairs/00000000000000000001.json"
                first_pair.write_bytes(first_pair.read_bytes() + b"\n\n")
                pairs_before = {path.name: path.read_bytes() for path in (match_dir / "pairs").glob("*.json")}

                # Status CLI works and reports interrupted state
                buf = io.StringIO()
                with redirect_stdout(buf):
                    self.assertEqual(
                        loop.main(
                            [
                                "status",
                                "--name",
                                "r-flow",
                                "--repo-root",
                                str(repo),
                                "--data-loop-dir",
                                str(data_loop),
                            ]
                        ),
                        0,
                    )
                status_before = json.loads(buf.getvalue())
                self.assertEqual(status_before["status"], "interrupted")
                self.assertEqual(status_before["proposals"][pid]["stc_seed"], stc_seed)
                self.assertEqual(status_before["proposals"][pid]["match_run_dir"], stc_dir)

                # Extend CLI works while interrupted
                self.assertEqual(
                    loop.main(
                        [
                            "extend",
                            "--name",
                            "r-flow",
                            "--add-workstation-budget-hours",
                            "5",
                            "--repo-root",
                            str(repo),
                            "--data-loop-dir",
                            str(data_loop),
                        ]
                    ),
                    0,
                )

                # Remove STOP and run again -> must `--resume` same STC dir & seed, then run LTC, adopt, advance branch
                (data_loop / "r-flow" / "STOP").unlink()
                lr2 = runner.LoopRunner.load(repo_root=repo, data_loop_dir=data_loop, name="r-flow")
                self.assertAlmostEqual(
                    lr2.status()["remaining_workstation_hours"] - status_before["remaining_workstation_hours"], 5,
                )
                lr2.run(max_proposals=1)
                st_done = lr2.run_ledger.derive_state()
                self.assertEqual(st_done.proposals[pid].status, "adopted")
                self.assertEqual(_git(repo, "rev-parse", "loop/r-flow"), cand1)

                minase_calls = [
                    c for c in json.loads(state_path.read_text())["calls"] if c[:3] == ["minase", "match", "run"]
                ]
                self.assertEqual(len(minase_calls), 3)  # 1: STC start, 2: STC --resume, 3: LTC start
                self.assertIn("--run-dir", minase_calls[0])
                self.assertIn("--resume", minase_calls[1])
                self.assertEqual(
                    minase_calls[0][minase_calls[0].index("--run-dir") + 1],
                    minase_calls[1][minase_calls[1].index("--resume") + 1],
                )
                self.assertEqual(json.loads((match_dir / "manifest.json").read_text()), manifest_before)
                self.assertEqual({name: (match_dir / "pairs" / name).read_bytes() for name in pairs_before}, pairs_before)
                self.assertEqual(st_done.proposals[pid].stc_seed, stc_seed)
                self.assertEqual(minase_calls[0][minase_calls[0].index("--each") + 1], "time=10000+100")
                self.assertEqual(minase_calls[2][minase_calls[2].index("--each") + 1], "time=60000+200")
                md_files = list((data_loop / "r-flow" / "measurements").glob("*.md"))
                self.assertEqual(len(md_files), 2)

            finally:
                os.environ["PATH"] = old_path

    def test_finish_after_stop_leaves_pending_proposal_unadopted(self):
        with tempfile.TemporaryDirectory() as tmp:
            with self._started_strength_run(Path(tmp), "r-finish") as (lr, repo, base, meta):
                source = repo / "crates/minase/src/search/alphabeta/search.rs"
                source.write_text(SAMPLE_SEARCH_RS.replace("80", "91"))
                _git(repo, "commit", "-am", "feat(search): adopted candidate")
                adopted = _git(repo, "rev-parse", "HEAD")
                lr.run_ledger.append({
                    "event_type": "proposal_registered", "proposal_id": "p0001", "parent_proposal_id": None,
                    "kind": "strength", "perspective": "1", "claim": "adopted candidate",
                    "baseline_commit": base, "proposal_commit": adopted,
                    "diagnosis": {"condition": "bench", "observed": "600", "reason": "active"},
                })
                lr.run_ledger.append({"event_type": "branch_advanced", "proposal_id": "p0001", "stacked": False})
                _git(repo, "update-ref", f"refs/heads/{lr.branch}", adopted)

                source.write_text(SAMPLE_SEARCH_RS.replace("80", "92"))
                _git(repo, "commit", "-am", "feat(search): pending candidate")
                candidate = _git(repo, "rev-parse", "HEAD")
                pid = lr.enqueue_prepared_proposal(
                    kind="strength", proposal_commit=candidate, perspective="2", claim="pending candidate",
                    diagnosis=ledger.Diagnosis(condition="bench", observed="610", reason="active"),
                )
                (lr.directory / "STOP").write_text("stop\n")
                lr.run()
                self.assertEqual(lr.status()["status"], "interrupted")
                self.assertEqual(loop.main([
                    "finish", "--name", "r-finish", "--repo-root", str(repo),
                    "--data-loop-dir", str(lr.directory.parent),
                ]), 0)
                status = lr.status()
                self.assertEqual(status["status"], "completed")
                self.assertEqual(status["proposals"][pid]["status"], "unadopted_on_finish")
                self.assertEqual(_git(repo, "rev-parse", "loop/r-finish"), adopted)
                calls = json.loads(Path(meta["state_file"]).read_text())["calls"]
                self.assertFalse(any(call[:3] == ["minase", "match", "run"] for call in calls))

    def test_startup_reconciliation_applies_branch_advance_only_once(self):
        with tempfile.TemporaryDirectory() as tmp:
            with self._started_strength_run(Path(tmp), "r-crash") as (lr, repo, _, _):
                source = repo / "crates/minase/src/search/alphabeta/search.rs"
                source.write_text(SAMPLE_SEARCH_RS.replace("80", "84"))
                _git(repo, "commit", "-am", "feat(search): crash recovery candidate")
                cand = _git(repo, "rev-parse", "HEAD")
                pid = lr.enqueue_prepared_proposal(
                    kind="strength",
                    proposal_commit=cand,
                    perspective="1",
                    claim="crash recovery",
                    diagnosis=ledger.Diagnosis(condition="bench", observed="300", reason="active"),
                )
                # Simulate crash right after intent_branch_advance before git branch ref was moved
                lr.run_ledger.append(
                    {
                        "event_type": "intent_branch_advance",
                        "proposal_id": pid,
                        "branch": "loop/r-crash",
                        "target_commit": cand,
                    }
                )
                lr.reconcile_startup()
                self.assertEqual(_git(repo, "rev-parse", "loop/r-crash"), cand)
                self.assertEqual(lr.run_ledger.derive_state().pending_branch_intents, {})

                # Calling reconcile_startup again is idempotent
                lr.reconcile_startup()
                self.assertEqual(_git(repo, "rev-parse", "loop/r-crash"), cand)
                self.assertEqual(
                    [event["proposal_id"] for event in lr.run_ledger.read_events()
                     if event["event_type"] == "branch_advanced"],
                    [pid],
                )

    def test_startup_reconciliation_checks_match_intent_and_reuses_seed_and_directory(self):
        from scripts.loop.ledger import LedgerError

        with tempfile.TemporaryDirectory() as tmp:
            with self._started_strength_run(Path(tmp), "r-match-crash") as (lr, repo, _, meta):
                source = repo / "crates/minase/src/search/alphabeta/search.rs"
                source.write_text(SAMPLE_SEARCH_RS.replace("80", "89"))
                _git(repo, "commit", "-am", "feat(search): next candidate after recovery")
                pid = lr.enqueue_prepared_proposal(
                    kind="strength", proposal_commit=_git(repo, "rev-parse", "HEAD"), perspective="2",
                    claim="match crash recovery", diagnosis=ledger.Diagnosis("bench", "305", "active"),
                )
                measurement = f"{pid}-stc"
                pre_seed = lr.shared_ledger.allocate_seed(lr.name, measurement)
                match_dir = str(lr.directory / "matches" / measurement)
                intent = {
                    "event_type": "intent_match_start",
                    "proposal_id": pid,
                    "stage": "stc",
                    "match_run_dir": match_dir,
                    "seed": pre_seed,
                }
                lr.run_ledger.append(intent | {"match_run_dir": match_dir + "-wrong"})
                with self.assertRaises(LedgerError):
                    lr.reconcile_startup()
                lr.run_ledger.append(intent | {"seed": pre_seed + 1})
                with self.assertRaises(LedgerError):
                    lr.reconcile_startup()
                lr.run_ledger.append(intent)
                lr.reconcile_startup()
                seeds_after = [
                    e for e in lr.shared_ledger.read_events() if e.get("event_type") == "seed_allocated"
                ]
                self.assertEqual(len(seeds_after), 1)
                lr.run(max_proposals=1)
                matches = [
                    call for call in json.loads(Path(meta["state_file"]).read_text())["calls"]
                    if call[:3] == ["minase", "match", "run"]
                ]
                stc_calls = [call for call in matches if "--run-dir" in call
                             and call[call.index("--run-dir") + 1] == match_dir]
                self.assertEqual(len(stc_calls), 1)
                self.assertEqual(stc_calls[0][stc_calls[0].index("--seed") + 1], str(pre_seed))
                allocated_stc = [
                    event["seed"] for event in lr.shared_ledger.read_events()
                    if event["event_type"] == "seed_allocated" and event["measurement_id"] == measurement
                ]
                self.assertEqual(allocated_stc, [pre_seed])

    def test_startup_reconciliation_holds_unresolved_rental_reservation(self):
        with tempfile.TemporaryDirectory() as tmp:
            with self._started_strength_run(Path(tmp), "r-crash") as (lr, _, _, _):
                lr.shared_ledger.reserve_vast_budget(
                    reservation_id="r-crash:b01",
                    run_name="r-crash",
                    amount_usd=5.0,
                    run_budget_usd=20.0,
                    external_rl3_spent_usd=0.0,
                )
                lr.run_ledger.append(
                    {
                        "event_type": "intent_vast_create",
                        "branch_id": "b01",
                        "reservation_id": "r-crash:b01",
                        "label": "minase-loop-r-crash-b01",
                        "amount_usd": 5.0,
                    }
                )
                # 借用機の一覧を照会できない間は、作成の意図に対応する借用機の有無を確かめられない。
                # 差し替えないと実際のvastaiを呼び、結果が作業機の認証と通信の状態で変わる。
                with mock.patch.object(
                    runner.zero_vast, "check_auth_and_list_instances",
                    side_effect=RuntimeError("instance listing unavailable"),
                ):
                    lr.reconcile_startup()
                self.assertAlmostEqual(
                    lr.shared_ledger.available_vast_budget(
                        run_name="r-crash",
                        run_budget_usd=20.0,
                        external_rl3_spent_usd=0.0,
                    ),
                    15.0,
                )
                status = lr.status()
                self.assertEqual(status["status"], "needs_investigation")
                self.assertIn("vast creation intent", status["status_reason"] or "")

    def test_kind_limit_blocks_new_sessions_but_allows_undecided_proposal_to_finish(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            repo, base, data_loop, meta = self._setup_fake_env(root)
            old_path = os.environ["PATH"]
            os.environ["PATH"] = meta["bin_dir"] + os.pathsep + old_path
            try:
                self.assertEqual(
                    loop.main(
                        [
                            "start",
                            "--name",
                            "r-over-kind",
                            "--deadline",
                            "2099-01-01T00:00:00+00:00",
                            "--workstation-budget-hours",
                            "10",
                            "--kind-limit",
                            "strength=0.001",
                            "--bench-cpu",
                            "2",
                            "--colab-budget-cu",
                            "0",
                            "--vast-budget-usd",
                            "0",
                            "--external-rl3-spent-usd",
                            "0",
                            "--session-budget-usd",
                            "5",
                            "--eval-file",
                            meta["eval_file"],
                            "--hachu-bin",
                            meta["hachu_bin"],
                            "--repo-root",
                            str(repo),
                            "--data-loop-dir",
                            str(data_loop),
                            "--clock-python",
                            meta["clock_python"],
                            "--sysfs-cpus-path",
                            meta["sysfs_cpus"],
                        ]
                    ),
                    0,
                )
                _git(repo, "checkout", "-b", "cand-over", base)
                (repo / "crates/minase/src/search/alphabeta/search.rs").write_text(
                    SAMPLE_SEARCH_RS.replace("80", "86")
                )
                _git(repo, "add", "crates/minase/src/search/alphabeta/search.rs")
                _git(repo, "commit", "-m", "feat(search): candidate past kind limit")
                cand_over = _git(repo, "rev-parse", "HEAD")
                _git(repo, "checkout", "master")

                lr_over = runner.LoopRunner.load(repo_root=repo, data_loop_dir=data_loop, name="r-over-kind")
                pid_over = lr_over.enqueue_prepared_proposal(
                    kind="strength",
                    proposal_commit=cand_over,
                    perspective="1",
                    claim="in-flight proposal",
                    diagnosis=ledger.Diagnosis(condition="bench", observed="400", reason="active"),
                )
                # Record 100s (> 0.001h = 3.6s) already spent on strength kind
                lr_over.run_ledger.append(
                    {
                        "event_type": "kind_time_recorded",
                        "kind": "strength",
                        "workstation_seconds": 100.0,
                    }
                )
                lr_over.run()
                st_over = lr_over.run_ledger.derive_state()
                self.assertEqual(st_over.proposals[pid_over].status, "adopted")
                self.assertEqual(st_over.run_status, "completed")
                state_file = Path(meta["state_file"])
                calls = json.loads(state_file.read_text())["calls"]
                self.assertEqual([call for call in calls if call[0] == "omp"], [])
            finally:
                os.environ["PATH"] = old_path

    def test_zero_session_budget_completes_without_starting_omp(self):
        with tempfile.TemporaryDirectory() as tmp:
            with self._started_strength_run(Path(tmp), "r-no-session-budget", session_budget="0") as (lr, _, _, meta):
                lr.run()
                self.assertEqual(lr.status()["status"], "completed")
                state = json.loads(Path(meta["state_file"]).read_text())
                self.assertEqual([call for call in state["calls"] if call[0] == "omp"], [])
                self.assertEqual(list((lr.directory / "sessions").glob("*")), [])

    def test_runner_stops_active_match_for_stop_marker_and_resumes_with_premerge_checks(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            repo, base, data_loop, meta = self._setup_fake_env(root)
            state_path = Path(meta["state_file"])
            old_path = os.environ["PATH"]
            os.environ["PATH"] = meta["bin_dir"] + os.pathsep + old_path
            try:
                self.assertEqual(
                    loop.main(
                        [
                            "start",
                            "--name",
                            "r-sig",
                            "--deadline",
                            "2099-01-01T00:00:00+00:00",
                            "--workstation-budget-hours",
                            "10",
                            "--kind-limit",
                            "strength=5",
                            "--bench-cpu",
                            "2",
                            "--colab-budget-cu",
                            "0",
                            "--vast-budget-usd",
                            "0",
                            "--external-rl3-spent-usd",
                            "0",
                            "--session-budget-usd",
                            "5",
                            "--eval-file",
                            meta["eval_file"],
                            "--hachu-bin",
                            meta["hachu_bin"],
                            "--repo-root",
                            str(repo),
                            "--data-loop-dir",
                            str(data_loop),
                            "--clock-python",
                            meta["clock_python"],
                            "--sysfs-cpus-path",
                            meta["sysfs_cpus"],
                        ]
                    ),
                    0,
                )
                _git(repo, "checkout", "-b", "cand-sig", base)
                (repo / "crates/minase/src/search/alphabeta/search.rs").write_text(
                    SAMPLE_SEARCH_RS.replace("80", "87")
                )
                _git(repo, "add", "crates/minase/src/search/alphabeta/search.rs")
                _git(repo, "commit", "-m", "feat(search): test process group signal")
                cand_sig = _git(repo, "rev-parse", "HEAD")
                _git(repo, "checkout", "master")

                # 1. Real runner-initiated SIGINT when STOP file appears while fake minase is sleeping
                data = json.loads(state_path.read_text())
                data["wait_for_runner_stop"] = True
                data["trigger_stop_marker_from_child"] = True
                state_path.write_text(json.dumps(data))

                lr = runner.LoopRunner.load(repo_root=repo, data_loop_dir=data_loop, name="r-sig")
                pid1 = lr.enqueue_prepared_proposal(
                    kind="strength",
                    proposal_commit=cand_sig,
                    perspective="1",
                    claim="signal stop",
                    diagnosis=ledger.Diagnosis(condition="bench", observed="100", reason="active"),
                )
                lr.run()
                st1 = lr.run_ledger.derive_state()
                self.assertEqual(st1.run_status, "interrupted")
                stc_seed = st1.proposals[pid1].stc_seed
                self.assertIsNotNone(stc_seed)
                (data_loop / "r-sig" / "STOP").unlink()

                # Resume finishes STC + LTC, verifies LTC seed is 1,000,000 apart, and runs exact pre-merge doc flags
                lr.run(max_proposals=1)
                st1_done = lr.run_ledger.derive_state()
                self.assertEqual(st1_done.proposals[pid1].status, "adopted")
                self.assertEqual(st1_done.proposals[pid1].ltc_seed, (stc_seed or 0) + 1_000_000)
                cargo_calls = [c for c in json.loads(state_path.read_text())["calls"] if c[0] == "cargo"]
                self.assertIn(
                    ["cargo", "doc", "--no-deps", "-p", "minase", "--lib", "--no-default-features", "--features", "embedded-pst-search"],
                    cargo_calls,
                )
                self.assertIn(
                    ["cargo", "test", "--doc", "-p", "minase", "--no-default-features", "--features", "embedded-pst-search"],
                    cargo_calls,
                )

            finally:
                os.environ["PATH"] = old_path

    def test_workstation_budget_expiring_during_match_interrupts_and_signals_child(self):
        with tempfile.TemporaryDirectory() as tmp:
            repo, base, data_loop, meta = self._setup_fake_env(Path(tmp))
            state_path = Path(meta["state_file"])
            old_path = os.environ["PATH"]
            os.environ["PATH"] = meta["bin_dir"] + os.pathsep + old_path
            try:
                self.assertEqual(
                    loop.main(
                        [
                            "start",
                            "--name",
                            "r-budget-mid",
                            "--deadline",
                            "2099-01-01T00:00:00+00:00",
                            "--workstation-budget-hours",
                            "0.0001",
                            "--bench-cpu",
                            "2",
                            "--colab-budget-cu",
                            "0",
                            "--vast-budget-usd",
                            "0",
                            "--external-rl3-spent-usd",
                            "0",
                            "--session-budget-usd",
                            "5",
                            "--eval-file",
                            meta["eval_file"],
                            "--hachu-bin",
                            meta["hachu_bin"],
                            "--repo-root",
                            str(repo),
                            "--data-loop-dir",
                            str(data_loop),
                            "--clock-python",
                            meta["clock_python"],
                            "--sysfs-cpus-path",
                            meta["sysfs_cpus"],
                        ]
                    ),
                    0,
                )
                _git(repo, "checkout", "-b", "cand-bmid", base)
                (repo / "crates/minase/src/search/alphabeta/search.rs").write_text(
                    SAMPLE_SEARCH_RS.replace("80", "91")
                )
                _git(repo, "add", "crates/minase/src/search/alphabeta/search.rs")
                _git(repo, "commit", "-m", "feat(search): mid-match budget interrupt")
                cand_bmid = _git(repo, "rev-parse", "HEAD")
                _git(repo, "checkout", "master")

                data = json.loads(state_path.read_text())
                data["mismatch_stdout_pairs"] = False
                data["wait_for_runner_stop"] = True
                data["trigger_stop_marker_from_child"] = False
                data["record_budget_stop"] = True
                state_path.write_text(json.dumps(data))

                lr_bmid = runner.LoopRunner.load(repo_root=repo, data_loop_dir=data_loop, name="r-budget-mid")
                budget_pid = lr_bmid.enqueue_prepared_proposal(
                    kind="strength",
                    proposal_commit=cand_bmid,
                    perspective="3",
                    claim="budget stop",
                    diagnosis=ledger.Diagnosis(condition="bench", observed="120", reason="active"),
                )
                budget_match = lr_bmid.directory / "matches" / f"{budget_pid}-stc"
                ready = budget_match / "child.pid"
                with mock.patch.object(runner, "time", SimpleNamespace(
                    monotonic=lambda: 1.0 if ready.is_file() else 0.0,
                )):
                    lr_bmid.run()
                self.assertEqual(lr_bmid.run_ledger.derive_state().run_status, "interrupted")
                received = budget_match / "received-signal"
                self.assertTrue(received.is_file(), "the active match did not receive the budget stop")
                self.assertEqual(received.read_text(), "SIGINT")
                patch = guards.inspect_proposal_commit(repo, base, cand_bmid).patch_id
                self.assertIsNotNone(patch)
                shared = ledger.SharedLedger(data_loop / "shared-ledger.jsonl")
                verdict = shared.check_submission_allowed(
                    patch_id=patch, parent_proposal_id=None, diagnosis=None, run_name="next-run",
                )
                self.assertFalse(verdict.ok)
                self.assertEqual(verdict.reason, "patch already measured")

            finally:
                os.environ["PATH"] = old_path

    def test_previously_measured_patch_is_rejected_before_match(self):
        with tempfile.TemporaryDirectory() as tmp:
            with self._started_strength_run(Path(tmp), "r-duplicate") as (lr, repo, base, meta):
                source = repo / "crates/minase/src/search/alphabeta/search.rs"
                source.write_text(SAMPLE_SEARCH_RS.replace("80", "91"))
                _git(repo, "commit", "-am", "feat(search): already measured candidate")
                commit = _git(repo, "rev-parse", "HEAD")
                patch = guards.inspect_proposal_commit(repo, base, commit).patch_id
                self.assertIsNotNone(patch)
                lr.shared_ledger.record_measurement_started(
                    run_name="previous-run", proposal_id="p0001", parent_proposal_id=None, patch_id=patch, stage="stc",
                )
                pid = lr.enqueue_prepared_proposal(
                    kind="strength", proposal_commit=commit, perspective="4", claim="previously measured patch",
                    diagnosis=ledger.Diagnosis("bench", "120", "active"),
                )
                lr.run(max_proposals=1)
                status = lr.status()
                self.assertEqual(status["proposals"][pid]["status"], "rejected")
                self.assertIn("patch already measured", status["proposals"][pid]["reason"] or "")
                self.assertNotEqual(status["status"], "needs_investigation")
                calls = json.loads(Path(meta["state_file"]).read_text())["calls"]
                self.assertFalse(any(call[:3] == ["minase", "match", "run"] for call in calls))

    def test_midmatch_fault_stops_run_and_extend_allows_distinct_proposal(self):
        with tempfile.TemporaryDirectory() as tmp:
            with self._started_strength_run(Path(tmp), "r-fault-mid") as (lr_fmid, repo, base, meta):
                state_path = Path(meta["state_file"])

                _git(repo, "checkout", "-b", "cand-fmid", base)
                (repo / "crates/minase/src/search/alphabeta/search.rs").write_text(
                    SAMPLE_SEARCH_RS.replace("80", "94")
                )
                _git(repo, "add", "crates/minase/src/search/alphabeta/search.rs")
                _git(repo, "commit", "-m", "feat(search): distinct mid-match fault candidate")
                cand_fmid = _git(repo, "rev-parse", "HEAD")
                _git(repo, "checkout", "master")

                data = json.loads(state_path.read_text())
                data["wait_for_runner_stop"] = True
                data["write_fault_pair_mid_run"] = True
                data["record_budget_stop"] = False
                state_path.write_text(json.dumps(data))

                pid_fault = lr_fmid.enqueue_prepared_proposal(
                    kind="strength",
                    proposal_commit=cand_fmid,
                    perspective="4b",
                    claim="fault stop",
                    diagnosis=ledger.Diagnosis(condition="bench", observed="125", reason="active"),
                )
                lr_fmid.run()
                received = lr_fmid.directory / "matches" / f"{pid_fault}-stc" / "received-signal"
                self.assertTrue(received.is_file(), "the active match did not receive the fault stop")
                self.assertEqual(received.read_text(), "SIGINT")
                st_fmid = lr_fmid.run_ledger.derive_state()
                self.assertEqual(st_fmid.run_status, "needs_investigation")
                self.assertIn("failure", st_fmid.status_reason or "")

                # Extending after a fault-induced needs_investigation closes the tainted proposal as `held`
                # instead of looping back into needs_investigation, allowing a subsequent clean proposal to adopt!
                data = json.loads(state_path.read_text())
                data["write_fault_pair_mid_run"] = False
                state_path.write_text(json.dumps(data))
                lr_fmid.extend(add_workstation_budget_hours=1)

                _git(repo, "checkout", "-b", "cand-after-ext", base)
                (repo / "crates/minase/src/search/alphabeta/search.rs").write_text(
                    SAMPLE_SEARCH_RS.replace("80", "95")
                )
                _git(repo, "add", "crates/minase/src/search/alphabeta/search.rs")
                _git(repo, "commit", "-m", "feat(search): clean candidate after extend")
                cand_after_ext = _git(repo, "rev-parse", "HEAD")
                _git(repo, "checkout", "master")

                pid_clean = lr_fmid.enqueue_prepared_proposal(
                    kind="strength",
                    proposal_commit=cand_after_ext,
                    perspective="4c",
                    claim="clean after extend",
                    diagnosis=ledger.Diagnosis(condition="bench", observed="140", reason="active"),
                )
                lr_fmid.run(max_proposals=1)
                st_after_ext = lr_fmid.run_ledger.derive_state()
                self.assertEqual(st_after_ext.proposals[pid_fault].status, "held")
                self.assertEqual(st_after_ext.proposals[pid_clean].status, "adopted")

    def test_run_cli_sigterm_ends_match_process_group(self):
        with tempfile.TemporaryDirectory() as tmp:
            with self._started_strength_run(Path(tmp), "r-sigterm") as (lr, repo, _, meta):
                source = repo / "crates/minase/src/search/alphabeta/search.rs"
                source.write_text(SAMPLE_SEARCH_RS.replace("80", "98"))
                _git(repo, "commit", "-am", "feat(search): parent sigterm test")
                cand_term = _git(repo, "rev-parse", "HEAD")
                state_path = Path(meta["state_file"])
                data = json.loads(state_path.read_text())
                data["wait_for_runner_stop"] = True
                data["spawn_match_child"] = True
                ready_path = Path(tmp) / "match-ready.sock"
                data["match_ready_socket"] = str(ready_path)
                state_path.write_text(json.dumps(data))

                pid_term = lr.enqueue_prepared_proposal(
                    kind="strength",
                    proposal_commit=cand_term,
                    perspective="6",
                    claim="sigterm cleanup",
                    diagnosis=ledger.Diagnosis(condition="bench", observed="160", reason="active"),
                )
                child_pid_file = lr.directory / "matches" / f"{pid_term}-stc" / "child.pid"
                import signal as _signal

                with socket.socket(socket.AF_UNIX, socket.SOCK_DGRAM) as ready:
                    ready.bind(str(ready_path))
                    ready.settimeout(10)
                    proc = subprocess.Popen(
                        [
                            sys.executable,
                            "-m",
                            "scripts.loop",
                            "run",
                            "--name",
                            lr.name,
                            "--repo-root",
                            str(repo),
                            "--data-loop-dir",
                            str(lr.directory.parent),
                        ],
                        cwd=Path(__file__).resolve().parents[2],
                        stdout=subprocess.PIPE,
                        stderr=subprocess.PIPE,
                        text=True,
                    )
                    try:
                        self.assertEqual(ready.recv(16), b"ready")
                        child_pid = int(child_pid_file.read_text().strip())
                        descendant = int(child_pid_file.with_name("grandchild.pid").read_text())
                        descriptor = os.pidfd_open(descendant)
                        try:
                            proc.send_signal(_signal.SIGTERM)
                            proc.communicate(timeout=10)
                            self.assertEqual(lr.status()["status"], "interrupted")
                            with self.assertRaises(ProcessLookupError):
                                os.kill(child_pid, 0)
                            poller = select.poll()
                            poller.register(descriptor, select.POLLIN)
                            self.assertTrue(poller.poll(1000), "match descendant survived runner SIGTERM")
                        finally:
                            try:
                                _signal.pidfd_send_signal(descriptor, _signal.SIGKILL)
                            except ProcessLookupError:
                                pass
                            os.close(descriptor)
                    finally:
                        if proc.poll() is None:
                            proc.kill()
                            proc.communicate()

    def test_inconsistent_match_stdout_stops_before_adoption_and_can_be_finished(self):
        with tempfile.TemporaryDirectory() as tmp:
            with self._started_strength_run(Path(tmp), "r-sig") as (lr, repo, base, meta):
                source = repo / "crates/minase/src/search/alphabeta/search.rs"
                source.write_text(SAMPLE_SEARCH_RS.replace("80", "89"))
                _git(repo, "commit", "-am", "feat(search): test stdout mismatch")
                state_path = Path(meta["state_file"])
                data = json.loads(state_path.read_text())
                data["mismatch_stdout_pairs"] = True
                state_path.write_text(json.dumps(data))
                pid = lr.enqueue_prepared_proposal(
                    kind="strength", proposal_commit=_git(repo, "rev-parse", "HEAD"), perspective="2",
                    claim="mismatch", diagnosis=ledger.Diagnosis("bench", "200", "active"),
                )
                lr.run(max_proposals=1)
                state = lr.run_ledger.derive_state()
                self.assertEqual(state.run_status, "needs_investigation")
                self.assertIn("stdout does not agree with saved records", state.proposals[pid].reason or "")
                self.assertNotEqual(state.proposals[pid].status, "adopted")
                self.assertEqual(_git(repo, "rev-parse", lr.branch), base)
                output = subprocess.run(
                    [sys.executable, "-m", "scripts.loop", "status", "--name", lr.name,
                     "--repo-root", str(repo), "--data-loop-dir", str(lr.directory.parent)],
                    cwd=Path(__file__).resolve().parents[2], check=True, capture_output=True, text=True,
                )
                self.assertEqual(json.loads(output.stdout)["status"], "needs_investigation")
                lr.finish()
                finished = lr.run_ledger.derive_state()
                self.assertEqual(finished.run_status, "completed")
                self.assertEqual(finished.proposals[pid].status, "unadopted_on_finish")

    def test_match_stdout_failure_counts_must_agree_with_saved_pairs(self):
        with tempfile.TemporaryDirectory() as tmp:
            with self._started_strength_run(Path(tmp), "r-failure-count") as (lr, repo, base, meta):
                source = repo / "crates/minase/src/search/alphabeta/search.rs"
                source.write_text(SAMPLE_SEARCH_RS.replace("80", "89"))
                _git(repo, "commit", "-am", "feat(search): mismatch in reported failure counts")
                state_path = Path(meta["state_file"])
                data = json.loads(state_path.read_text())
                data["mismatch_stdout_failures"] = True
                state_path.write_text(json.dumps(data))
                pid = lr.enqueue_prepared_proposal(
                    kind="strength", proposal_commit=_git(repo, "rev-parse", "HEAD"), perspective="2",
                    claim="failure count mismatch", diagnosis=ledger.Diagnosis("bench", "200", "active"),
                )

                lr.run(max_proposals=1)

                state = lr.run_ledger.derive_state()
                self.assertEqual(state.run_status, "needs_investigation")
                self.assertIn("stdout does not agree with saved records", state.proposals[pid].reason or "")
                self.assertEqual(_git(repo, "rev-parse", lr.branch), base)
                self.assertFalse((lr.directory / "measurements" / f"{pid}-stc.md").exists())

    def test_negative_llr_at_stc_cap_rejects_but_allows_diagnosed_retry(self):
        with tempfile.TemporaryDirectory() as tmp:
            with self._started_strength_run(Path(tmp), "r-cap") as (lr, repo, base, meta):
                strength_copy = lr.directory / "kinds/strength.toml"
                strength_copy.write_text(strength_copy.read_text().replace("stc_max_pairs = 3000", "stc_max_pairs = 1"))
                lr = runner.LoopRunner.load(repo_root=repo, data_loop_dir=lr.directory.parent, name=lr.name)
                candidates = []
                for margin in ("96", "97"):
                    _git(repo, "checkout", "--detach", base)
                    source = repo / "crates/minase/src/search/alphabeta/search.rs"
                    source.write_text(SAMPLE_SEARCH_RS.replace("80", margin))
                    _git(repo, "commit", "-am", f"feat(search): margin {margin}")
                    candidates.append(_git(repo, "rev-parse", "HEAD"))
                _git(repo, "checkout", "master")
                state_path = Path(meta["state_file"])
                data = json.loads(state_path.read_text())
                data["stc_cap_negative_llr"] = True
                state_path.write_text(json.dumps(data))
                rejected = lr.enqueue_prepared_proposal(
                    kind="strength", proposal_commit=candidates[0], perspective="5",
                    claim="negative llr", diagnosis=ledger.Diagnosis("bench", "150", "active"),
                )
                lr.run(max_proposals=1)
                self.assertEqual(lr.run_ledger.derive_state().proposals[rejected].status, "rejected")
                retry = lr.enqueue_prepared_proposal(
                    kind="strength", proposal_commit=candidates[1], parent_proposal_id=rejected, perspective="5",
                    claim="retry cap neg llr", diagnosis=ledger.Diagnosis("bench", "excluded 80% -> 20%", "fix guard"),
                )
                lr.run(max_proposals=1)
                self.assertEqual(lr.run_ledger.derive_state().proposals[retry].status, "adopted")

    def test_held_proposal_does_not_block_next_session(self):
        with tempfile.TemporaryDirectory() as tmp:
            with self._started_strength_run(Path(tmp), "r-held") as (lr, repo, base, meta):
                # An edit to an existing test remains held after LTC H1.
                _git(repo, "checkout", "-b", "cand-testedit", base)
                (repo / "crates/minase/src/search/alphabeta/search.rs").write_text(
                    SAMPLE_SEARCH_RS.replace("futility_margin(2) > 0", "futility_margin(2) >= 0")
                )
                _git(repo, "add", "crates/minase/src/search/alphabeta/search.rs")
                _git(repo, "commit", "-m", "feat(search): edit inline test")
                cand_held = _git(repo, "rev-parse", "HEAD")
                _git(repo, "checkout", "master")

                pid_held = lr.enqueue_prepared_proposal(
                    kind="strength",
                    proposal_commit=cand_held,
                    perspective="1",
                    claim="held candidate",
                    diagnosis=ledger.Diagnosis(condition="bench", observed="100", reason="active"),
                )
                state_file = Path(meta["state_file"])
                data = json.loads(state_file.read_text())
                data["omp_queue"] = [exhausted_omp_step()]
                state_file.write_text(json.dumps(data))
                lr.run()
                st = lr.run_ledger.derive_state()
                self.assertEqual(st.proposals[pid_held].status, "held")
                self.assertIn("strength", st.exhausted_kinds)
                self.assertEqual(st.run_status, "completed")
                calls = json.loads(state_file.read_text())["calls"]
                self.assertEqual(len([call for call in calls if call[:1] == ["omp"]]), 1)

    def test_failed_premerge_check_rejects_candidate_without_advancing_branch(self):
        with tempfile.TemporaryDirectory() as tmp:
            with self._started_strength_run(Path(tmp), "r-doc-fail") as (lr, repo, base, meta):
                # The candidate fails cargo doc after passing LTC.
                _git(repo, "checkout", "-b", "cand-doc-fail", base)
                (repo / "crates/minase/src/search/alphabeta/search.rs").write_text(
                    SAMPLE_SEARCH_RS.replace("80", "93")
                )
                _git(repo, "add", "crates/minase/src/search/alphabeta/search.rs")
                _git(repo, "commit", "-m", "feat(search): candidate failing cargo doc")
                cand_doc_fail = _git(repo, "rev-parse", "HEAD")
                _git(repo, "checkout", "master")

                cargo_bin = Path(meta["bin_dir"]) / "cargo"
                cargo_bin.write_text(
                    cargo_bin.read_text().replace(
                        "sys.exit(0)\n",
                        "if args and args[0] == 'doc':\n    sys.stderr.write('broken rustdoc link\\n')\n    sys.exit(1)\nsys.exit(0)\n",
                    )
                )
                pid_doc = lr.enqueue_prepared_proposal(
                    kind="strength",
                    proposal_commit=cand_doc_fail,
                    perspective="2",
                    claim="doc fail",
                    diagnosis=ledger.Diagnosis(condition="bench", observed="110", reason="active"),
                )
                lr.run(max_proposals=1)
                st_doc = lr.run_ledger.derive_state()
                self.assertEqual(st_doc.proposals[pid_doc].status, "rejected")
                self.assertIn("broken rustdoc link", st_doc.proposals[pid_doc].reason or "")
                self.assertEqual(_git(repo, "rev-parse", "loop/r-doc-fail"), base)


if __name__ == "__main__":
    unittest.main()
