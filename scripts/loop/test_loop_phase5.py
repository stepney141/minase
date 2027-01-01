#!/usr/bin/env python3
"""Spec-first tests for Phase 5: training_branch kind, fixed-opponent evaluation, bootstrap CI, and vast loop integration."""

from dataclasses import replace
from fractions import Fraction
import hashlib
import json
import os
from pathlib import Path
import shutil
from statistics import quantiles
import subprocess
import sys
import tempfile
import unittest
from unittest import mock

REPO_ROOT = Path(__file__).resolve().parents[2]
if str(REPO_ROOT) not in sys.path:
    sys.path.insert(0, str(REPO_ROOT))

from scripts.loop import kinds, ledger, runner, session, zero_eval
from scripts.vast.zero import zero_vast
from scripts.vast.zero.test_vast_zero import COMMIT, build_mini_alphazero_root, make_offer


def write_pair_records(run_dir: Path, categories: list[int | None], *, seed: int = 1_000_000) -> Path:
    """Create deterministic match harness pair records with shared opening per pair_number."""
    pairs_dir = run_dir / "pairs"
    pairs_dir.mkdir(parents=True, exist_ok=True)
    net_sha = "5" * 64
    (run_dir / "manifest.json").write_text(
        json.dumps(
            {
                "seed": seed,
                "rules_source": "lishogi",
                "max_ply": 4096,
                "mode": {"kind": "elo", "pairs": len(categories)},
                "candidate": {
                    "identity": {
                        "kind": "commit",
                        "hash": "8e419486e7cf5c93bbefb4f856bc203f2213cd21",
                        "args": ["--search", "mcts"],
                    },
                    "options": [["NnModel", "/tmp/model.onnx"], ["NnBatchSize", "16"]],
                    "limit": {"nodes": 800},
                    "network_sha256": net_sha,
                },
                "baseline": {
                    "identity": {
                        "kind": "commit",
                        "hash": "45d5db5498e1739b2307b3719891a1eec24f7fbd",
                        "args": ["--rules", "lishogi"],
                    },
                    "options": [],
                    "limit": {"nodes": 500},
                    "network_sha256": "6" * 64,
                },
                "engine_threads": {"candidate": 1, "baseline": 1},
                "hash_mb": {"candidate": 16, "baseline": 16},
            }
        )
        + "\n",
        encoding="utf-8",
    )
    (run_dir / "summary.json").write_text(
        json.dumps(
            {
                "active_wall_time_ns": 3_600_000_000_000,
                "interrupted": False,
                "invocation_active": False,
            }
        )
        + "\n",
        encoding="utf-8",
    )
    (run_dir / "invocations.json").write_text(
        json.dumps([{"target_pairs": len(categories)}]) + "\n",
        encoding="utf-8",
    )
    for idx, category in enumerate(categories, 1):
        game_term = (
            {"kind": "cutoff"}
            if category is None
            else {"kind": "adjudicated_win", "winner": "black", "reason": "royal_capture"}
        )
        pair = {
            "pair_number": idx,
            "category": category,
            "opening": {"seed": seed + idx, "moves": [f"m{idx}"]},
            "games": [
                {"candidate_color": "black", "turns": [], "termination": game_term},
                {"candidate_color": "white", "turns": [], "termination": game_term},
            ],
        }
        (pairs_dir / f"{idx:020d}.json").write_text(json.dumps(pair) + "\n", encoding="utf-8")
    return run_dir


class TrainingKindConfigTests(unittest.TestCase):
    def test_loads_all_four_kinds_in_order_with_training_contract(self):
        loaded = kinds.load_kinds_dir(REPO_ROOT / "scripts/loop/kinds")
        self.assertEqual([k.name for k in loaded], ["strength", "speed", "cleanup", "training"])
        training = loaded[3]
        self.assertEqual(training.strategy, kinds.Strategy.TRAINING_BRANCH)
        self.assertEqual(training.commit_types, ())
        self.assertEqual(training.allowed_paths, ())
        self.assertEqual(training.settings["cycles_per_branch"], 10)
        self.assertEqual(training.settings["estimated_branch_hours"], 10.0)
        self.assertEqual(training.settings["branch_from"], 100)
        self.assertEqual(training.settings["screening_pairs"], 100)
        self.assertEqual(training.settings["ranking_pairs"], 400)
        self.assertEqual(training.settings["top_branches_to_extend"], 2)
        controls = training.settings["control_settings"]
        self.assertEqual(controls["replay_buffer_games"], 24000)
        self.assertEqual(controls["value_lambda"], 0.667)
        self.assertEqual(controls["sample_multiplier"], 4)

    def test_training_kind_enforces_20h_vast_duration_and_per_gpu_16gb_ram(self):
        training = kinds.load_kind_file(REPO_ROOT / "scripts/loop/kinds/training.toml")
        short_duration = make_offer(id=101, duration=20.0 * 3600 - 1, dph_total=0.40)
        multi_gpu_12gb_each = make_offer(
            id=102,
            num_gpus=2,
            gpu_ram=12288,
            gpu_total_ram=24576,
            compute_cap=860,
            dlperf=72.0,
            cpu_cores_effective=16.0,
            cpu_ram=65536,
            duration=20.0 * 3600,
            dph_total=0.35,
        )
        valid_16gb_single = make_offer(
            id=103,
            num_gpus=1,
            gpu_ram=16303,
            compute_cap=1200,
            dlperf=68.5,
            cpu_cores_effective=8.0,
            cpu_ram=32768,
            duration=20.0 * 3600,
            dph_total=0.50,
        )
        selected = zero_vast.select_offers(
            [short_duration, multi_gpu_12gb_each, valid_16gb_single],
            available_budget_usd=30.0,
            estimated_branch_hours=training.settings["estimated_branch_hours"],
            disk_gb=training.settings["disk_gb"],
            upload_bytes_cap=1_000_000_000,
            download_bytes_cap=1_000_000_000,
        )
        self.assertEqual([offer["id"] for offer, _ in selected], [103])
        self.assertEqual(selected[0][1].max_runtime_hours, 20.0)
        self.assertEqual(selected[0][1].self_stop_hours, 19.5)

    def test_training_kind_rejects_missing_required_fields(self):
        with tempfile.TemporaryDirectory() as tmp:
            bad = Path(tmp) / "bad.toml"
            bad.write_text(
                'name = "training"\norder = 4\nstrategy = "training_branch"\n'
                'commit_types = []\nallowed_paths = []\nexcluded_paths = []\nforbid_time_params_in = []\n',
                encoding="utf-8",
            )
            with self.assertRaises(kinds.KindConfigError):
                kinds.load_kind_file(bad)

    def test_training_kind_rejects_invalid_overrides_individually(self):
        definition = kinds.load_kind_file(REPO_ROOT / "scripts/loop/kinds/training.toml")
        settings = dict(definition.settings)
        controls = settings.pop("control_settings")
        profiles = settings.pop("colab_profiles")
        settings.update(name="training", order=4, strategy="training_branch",
                        commit_types=[], allowed_paths=[], excluded_paths=[], forbid_time_params_in=[])
        with tempfile.TemporaryDirectory() as tmp:
            path = Path(tmp) / "kind.toml"

            def write_kind(values):
                main = [f"{key} = {json.dumps(value)}" for key, value in values.items()]
                profile_lines = []
                for gpu, profile in profiles.items():
                    profile_lines.append(f"[colab_profiles.{gpu}]")
                    profile_lines.extend(f"{key} = {json.dumps(value)}" for key, value in profile.items())
                table = [f"{key} = {json.dumps(value)}" for key, value in controls.items()]
                path.write_text("\n".join([*main, *profile_lines, "[control_settings]", *table, ""]), encoding="utf-8")

            write_kind(settings)
            self.assertEqual(kinds.load_kind_file(path).strategy, kinds.Strategy.TRAINING_BRANCH)
            for key, value in (
                ("top_branches_to_extend", 3),
                ("max_branches_per_session", 4),
                ("mcts_commit", "HEAD"),
                ("mcts_commit", "f" * 40),
                ("disk_gb", 99),
                ("mcts_simulations", 400),
            ):
                with self.subTest(key=key, value=value):
                    write_kind(settings | {key: value})
                    with self.assertRaises(kinds.KindConfigError):
                        kinds.load_kind_file(path)


class ZeroEvalAndBootstrapTests(unittest.TestCase):
    def setUp(self):
        self._tmp = tempfile.TemporaryDirectory(prefix="minase-zero-eval-")
        self.addCleanup(self._tmp.cleanup)
        self.root = Path(self._tmp.name)

    def test_build_fixed_opponent_match_command_uses_pinned_commits_and_lishogi_rules(self):
        cmd_new = zero_eval.build_alphabeta_match_command(
            harness=Path("/bin/minase"),
            run_dir=Path("/data/m1"),
            net_path=Path("/nets/c0110.onnx"),
            seed=2_000_000,
            pairs=100,
            concurrency=4,
        )
        self.assertEqual(
            cmd_new,
            [
                "compute",
                "/bin/minase",
                "match",
                "run",
                "--run-dir",
                "/data/m1",
                "--seed",
                "2000000",
                "--candidate",
                "commit:8e419486e7cf5c93bbefb4f856bc203f2213cd21",
                "--candidate-args",
                "--search mcts",
                "--candidate-option",
                "NnModel=/nets/c0110.onnx",
                "--candidate-option",
                "NnBatchSize=16",
                "--candidate-option",
                "NnCacheDir=/data/trt-cache",
                "--candidate-limit",
                "nodes=800",
                "--baseline",
                "commit:45d5db5498e1739b2307b3719891a1eec24f7fbd",
                "--baseline-args",
                "--rules lishogi",
                "--baseline-limit",
                "nodes=500",
                "--rules",
                "lishogi",
                "--max-ply",
                "4096",
                "--concurrency",
                "4",
                "elo",
                "--pairs",
                "100",
            ],
        )
        cmd_ext = zero_eval.build_alphabeta_resume_command(
            harness=Path("/bin/minase"),
            run_dir=Path("/data/m1"),
            target_pairs=400,
        )
        self.assertEqual(
            cmd_ext,
            ["compute", "/bin/minase", "match", "run", "--resume", "/data/m1", "--target-pairs", "400"],
        )

    @staticmethod
    def _fixed_eval_hold(*, failures=0, valid=100, discarded=0, rate=Fraction(1, 5)):
        return zero_eval.fixed_eval_hold(
            failures=failures, valid=valid, discarded=discarded, rate=rate,
            max_discarded_ratio=0.05, min_score_rate=0.10, max_score_rate=0.90,
        )

    def test_fixed_eval_allows_up_to_five_percent_discarded(self):
        for discarded, expected in (
            (4, (False, None)),
            (5, (False, None)),
            (6, (True, "discarded pair ratio exceeds limit")),
        ):
            with self.subTest(discarded=discarded):
                self.assertEqual(self._fixed_eval_hold(valid=100 - discarded, discarded=discarded), expected)

    def test_fixed_eval_includes_ten_percent_score_rate(self):
        for points, expected in (
            (39, (True, "score rate outside evaluation range")),
            (40, (False, None)),
            (41, (False, None)),
        ):
            with self.subTest(points=points):
                self.assertEqual(self._fixed_eval_hold(rate=Fraction(points, 400)), expected)

    def test_fixed_eval_includes_ninety_percent_score_rate(self):
        for points, expected in (
            (359, (False, None)),
            (360, (False, None)),
            (361, (True, "score rate outside evaluation range")),
        ):
            with self.subTest(points=points):
                self.assertEqual(self._fixed_eval_hold(rate=Fraction(points, 400)), expected)

    def test_fixed_eval_reports_the_highest_priority_hold_reason(self):
        for failures, valid, discarded, reason in (
            (2, 0, 100, "2 engine failures or forfeits"),
            (0, 0, 100, "no valid pairs"),
            (0, 94, 6, "discarded pair ratio exceeds limit"),
            (0, 95, 5, "score rate outside evaluation range"),
        ):
            with self.subTest(failures=failures, valid=valid, discarded=discarded):
                self.assertEqual(
                    self._fixed_eval_hold(failures=failures, valid=valid, discarded=discarded, rate=Fraction(0)),
                    (True, reason),
                )

    def test_fixed_eval_marks_saved_matches_with_excess_discards_as_held(self):
        path = write_pair_records(self.root / "excess-discards", [None, 0, 2, 4])
        result = zero_eval.inspect_fixed_eval(path)
        self.assertTrue(result.held)
        self.assertEqual(result.hold_reason, "discarded pair ratio exceeds limit")

    def test_fixed_eval_reads_pair_numbers_openings_scores_and_discards(self):
        path = write_pair_records(self.root / "pair-scores", [2, None, 4, 3, 0], seed=900)
        result = zero_eval.inspect_fixed_eval(path)
        self.assertEqual(
            result.pairs,
            (
                zero_eval.PairScore(1, {"seed": 901, "moves": ["m1"]}, 0.5),
                zero_eval.PairScore(2, {"seed": 902, "moves": ["m2"]}, None),
                zero_eval.PairScore(3, {"seed": 903, "moves": ["m3"]}, 1.0),
                zero_eval.PairScore(4, {"seed": 904, "moves": ["m4"]}, 0.75),
                zero_eval.PairScore(5, {"seed": 905, "moves": ["m5"]}, 0.0),
            ),
        )

    @staticmethod
    def _summary_for_pair_scores(scores, score_rate, *, seed=1):
        pairs = tuple(zero_eval.PairScore(number, {"seed": seed + number, "moves": []}, score)
                      for number, score in enumerate(scores, 1))
        discarded = scores.count(None)
        return zero_eval.FixedEvalSummary(
            pairs=pairs, attempted_pairs=len(pairs), valid_pairs=len(pairs) - discarded,
            discarded_pairs=discarded, engine_failures=0, score_rate=score_rate, held=False, hold_reason=None,
        )

    def test_paired_bootstrap_zero_upper_bound_discarded_bounds_and_top_two_selection(self):
        ctrl1 = self._summary_for_pair_scores([1.0] * 20 + [0.0] * 80, 0.20)
        ctrl2 = self._summary_for_pair_scores([1.0] * 24 + [0.0] * 76, 0.24)

        # Identical pair outcomes have a zero interval and must not be dropped.
        ci_same = zero_eval.paired_bootstrap_vs_control(ctrl1, ctrl1, seed=12345)
        self.assertEqual((ci_same.valid_both.mean, ci_same.valid_both.lower, ci_same.valid_both.upper), (0.0, 0.0, 0.0))
        self.assertFalse(ci_same.dropped)

        # Clearly worse branch: wins only 10 of ctrl1's 20 winning pairs -> every diff <= 0, 10 diffs == -1.0 -> upper < 0 -> dropped!
        worse = self._summary_for_pair_scores([1.0] * 10 + [0.0] * 90, 0.10)
        ci_worse = zero_eval.paired_bootstrap_vs_control(worse, ctrl1, seed=12345)
        self.assertLess(ci_worse.valid_both.upper, 0.0)
        self.assertTrue(ci_worse.dropped)

        # One-sided discarded pairs: candidate has 2 discarded pairs where ctrl1 had 0 -> valid_both has 98 pairs,
        # while discarded_as_losses substitutes 0.0 (2 losses) and discarded_as_wins substitutes 1.0 (2 wins).
        one_disc = self._summary_for_pair_scores([1.0] * 22 + [None] * 2 + [0.0] * 76, 22 / 98)
        ci_disc = zero_eval.paired_bootstrap_vs_control(one_disc, ctrl1, seed=12345)
        self.assertEqual(ci_disc.valid_both.pair_count, 98)
        self.assertEqual(ci_disc.discarded_as_losses.pair_count, 100)
        self.assertEqual(ci_disc.discarded_as_wins.pair_count, 100)
        self.assertAlmostEqual(ci_disc.valid_both.mean, 2 / 98)
        self.assertAlmostEqual(ci_disc.discarded_as_losses.mean, 2 / 100)
        self.assertAlmostEqual(ci_disc.discarded_as_wins.mean, 4 / 100)
        control_discarded = zero_eval.paired_bootstrap_vs_control(ctrl1, one_disc, seed=12345)
        self.assertAlmostEqual(control_discarded.valid_both.mean, -2 / 98)
        self.assertAlmostEqual(control_discarded.discarded_as_losses.mean, -2 / 100)
        self.assertAlmostEqual(control_discarded.discarded_as_wins.mean, -4 / 100)

        # Mismatched opening seed must raise ValueError.
        wrong_seed = self._summary_for_pair_scores([1.0] * 20 + [0.0] * 80, 0.20, seed=999)
        with self.assertRaisesRegex(ValueError, "opening"):
            zero_eval.paired_bootstrap_vs_control(wrong_seed, ctrl1, seed=12345)
        wrong_pair = replace(ctrl1, pairs=(replace(ctrl1.pairs[0], pair_number=999), *ctrl1.pairs[1:]))
        with self.assertRaisesRegex(ValueError, "number"):
            zero_eval.paired_bootstrap_vs_control(wrong_pair, ctrl1, seed=12345)

        # Branch selection for 400-pair extension:
        # - b_only_one (22%) beats ctrl1 (20%) but NOT ctrl2 (24%) -> NOT selected!
        # - b_tie_ctrl2 (24%) ties ctrl2 (24%) -> NOT selected (must beat BOTH controls)!
        # - b_good1 (28%), b_good2 (35%), b_good3 (31%) all beat both controls -> top 2 are [b_good2, b_good3]!
        b_only_one = self._summary_for_pair_scores([1.0] * 22 + [0.0] * 78, 0.22)
        b_tie_ctrl2 = ctrl2
        b_good1 = self._summary_for_pair_scores([1.0] * 28 + [0.0] * 72, 0.28)
        b_good2 = self._summary_for_pair_scores([1.0] * 35 + [0.0] * 65, 0.35)
        b_good3 = self._summary_for_pair_scores([1.0] * 31 + [0.0] * 69, 0.31)

        selected_ids = zero_eval.select_top_branches_for_extension(
            control1=ctrl1,
            control2=ctrl2,
            candidates=[
                ("b_only_one", b_only_one, zero_eval.paired_bootstrap_vs_control(b_only_one, ctrl1, seed=1)),
                ("b_tie_ctrl2", b_tie_ctrl2, zero_eval.paired_bootstrap_vs_control(b_tie_ctrl2, ctrl1, seed=1)),
                ("b_good1", b_good1, zero_eval.paired_bootstrap_vs_control(b_good1, ctrl1, seed=1)),
                ("b_good2", b_good2, zero_eval.paired_bootstrap_vs_control(b_good2, ctrl1, seed=1)),
                ("b_good3", b_good3, zero_eval.paired_bootstrap_vs_control(b_good3, ctrl1, seed=1)),
            ],
            limit=2,
        )
        self.assertEqual(selected_ids, ["b_good2", "b_good3"])
        # Even when no stronger branch competes for the top-2 slots, beating only one control or tying must return [].
        self.assertEqual(
            zero_eval.select_top_branches_for_extension(
                control1=ctrl1,
                control2=ctrl2,
                candidates=[
                    ("b_only_one", b_only_one, zero_eval.paired_bootstrap_vs_control(b_only_one, ctrl1, seed=1)),
                    ("b_tie_ctrl2", b_tie_ctrl2, zero_eval.paired_bootstrap_vs_control(b_tie_ctrl2, ctrl1, seed=1)),
                ],
                limit=2,
            ),
            [],
        )

    def test_quantile_linearly_interpolates_between_adjacent_values(self):
        # Four values have three index steps. One quarter is three quarters
        # of the way from 0 to 8; three quarters is a quarter from 16 to 32.
        values = [0.0, 8.0, 16.0, 32.0]
        self.assertEqual(zero_eval.interpolated_quantile(values, 0.25), 6.0)
        self.assertEqual(zero_eval.interpolated_quantile(values, 0.75), 20.0)

    def test_bootstrap_produces_one_mean_per_replicate(self):
        self.assertEqual(len(zero_eval.bootstrap_means([0.0, 1.0], seed=1)), 10_000)
        self.assertEqual(len(zero_eval.bootstrap_means([0.0, 1.0], seed=1, replicates=7)), 7)

    def test_paired_bootstrap_constant_differences_give_point_intervals(self):
        control = self._summary_for_pair_scores([0.5] * 4, 0.5)
        candidate = self._summary_for_pair_scores([0.75] * 4, 0.75)
        comparison = zero_eval.paired_bootstrap_vs_control(candidate, control, seed=1, replicates=64)
        expected = zero_eval.BootstrapInterval(4, 0.25, 0.25, 0.25)
        self.assertEqual(comparison, zero_eval.PairedBootstrapComparison(expected, expected, expected))

    def test_paired_bootstrap_interval_uses_tail_ranks_of_resampled_means(self):
        control = self._summary_for_pair_scores([0.25] * 4, 0.25)
        candidate = self._summary_for_pair_scores([0.0, 0.25, 0.5, 0.75], 0.375)
        interval = zero_eval.paired_bootstrap_vs_control(candidate, control, seed=1, replicates=64).valid_both

        # Forty equal-probability bins put the two tail cutoffs at 2.5% and 97.5%.
        means = zero_eval.bootstrap_means([-0.25, 0.0, 0.25, 0.5], seed=1, replicates=64)
        cutoffs = quantiles(means, n=40, method="inclusive")
        self.assertAlmostEqual(interval.lower, cutoffs[0])
        self.assertAlmostEqual(interval.upper, cutoffs[-1])

    def test_paired_bootstrap_interval_shifts_with_all_differences(self):
        control = self._summary_for_pair_scores([0.25] * 4, 0.25)
        candidate = self._summary_for_pair_scores([0.0, 0.25, 0.5, 0.75], 0.375)
        shifted = self._summary_for_pair_scores([0.25, 0.5, 0.75, 1.0], 0.625)
        before = zero_eval.paired_bootstrap_vs_control(candidate, control, seed=1, replicates=64)
        self.assertLess(before.valid_both.lower, before.valid_both.upper)
        after = zero_eval.paired_bootstrap_vs_control(shifted, control, seed=1, replicates=64)
        for variant in ("valid_both", "discarded_as_losses", "discarded_as_wins"):
            with self.subTest(variant=variant):
                original = getattr(before, variant)
                translated = getattr(after, variant)
                self.assertAlmostEqual(translated.mean, original.mean + 0.25)
                self.assertAlmostEqual(translated.lower, original.lower + 0.25)
                self.assertAlmostEqual(translated.upper, original.upper + 0.25)


class TrainingSessionOutputTests(unittest.TestCase):
    def test_parses_up_to_three_training_branches_and_rejects_invalid_settings(self):
        training_kind = kinds.load_kind_file(REPO_ROOT / "scripts/loop/kinds/training.toml")
        valid_payload = json.dumps(
            {
                "outcome": "submit",
                "branches": [
                    {
                        "perspective": "1",
                        "claim": "cosine decay 0.01 -> 0.001",
                        "diagnosis": {
                            "condition": "RL-2 c100 extra",
                            "observed": "20.5% score",
                            "reason": "test cosine schedule alone",
                        },
                        "settings": {"lr": 0.01, "lr_schedule": "cosine"},
                    },
                    {
                        "perspective": "該当なし",
                        "claim": "2x sample multiplier",
                        "diagnosis": {
                            "condition": "RL-2 c100 extra",
                            "observed": "+230 Elo",
                            "reason": "test 2x sampling per cycle",
                        },
                        "settings": {"sample_multiplier": 2},
                    },
                ],
                "reason": None,
                "out_of_scope_ideas": None,
            }
        )
        payload = json.loads(valid_payload)
        first, second = payload["branches"]
        third = {
            "perspective": "6",
            "claim": "increase simulations",
            "diagnosis": {"condition": "fixed opponent", "observed": "40%", "reason": "test search budget"},
            "settings": {"simulations": 300},
        }
        branches = [first, second, third, first]
        expected = (
            session.TrainingSubmission(
                "1", "cosine decay 0.01 -> 0.001",
                ledger.Diagnosis("RL-2 c100 extra", "20.5% score", "test cosine schedule alone"),
                {"lr": 0.01, "lr_schedule": "cosine"},
            ),
            session.TrainingSubmission(
                "該当なし", "2x sample multiplier",
                ledger.Diagnosis("RL-2 c100 extra", "+230 Elo", "test 2x sampling per cycle"),
                {"sample_multiplier": 2},
            ),
            session.TrainingSubmission(
                "6", "increase simulations", ledger.Diagnosis("fixed opponent", "40%", "test search budget"),
                {"simulations": 300},
            ),
        )
        schema = json.loads((REPO_ROOT / "scripts/loop/training_output_schema.json").read_text(encoding="utf-8"))
        self.assertCountEqual(
            schema["properties"]["branches"]["items"]["properties"]["perspective"]["enum"],
            ["1", "2", "3", "4", "5", "6", "該当なし"],
        )
        for count in (1, 2, 3):
            with self.subTest(count=count):
                try:
                    parsed = session.parse_training_session_output(
                        json.dumps(payload | {"branches": branches[:count]}), kind=training_kind,
                    )
                except session.SessionOutputError as error:
                    self.fail(f"valid submission of {count} branches rejected: {error}")
                self.assertEqual(parsed.outcome, "submit")
                self.assertEqual(parsed.branches, expected[:count])
        for count in (0, 4):
            with self.subTest(count=count):
                with self.assertRaises(session.SessionOutputError):
                    session.parse_training_session_output(
                        json.dumps(payload | {"branches": branches[:count]}), kind=training_kind,
                    )

        bad_key = json.loads(valid_payload)
        bad_key["branches"][0]["settings"] = {"trainer_commit": "f" * 40}
        with self.assertRaises(session.SessionOutputError):
            session.parse_training_session_output(json.dumps(bad_key), kind=training_kind)

        bad_batch = json.loads(valid_payload)
        bad_batch["branches"][0]["settings"] = {"batch_size": 256, "micro_batch_size": 100}
        with self.assertRaises(session.SessionOutputError):
            session.parse_training_session_output(json.dumps(bad_batch), kind=training_kind)

        bad_persp = json.loads(valid_payload)
        bad_persp["branches"][0]["perspective"] = "7"
        with self.assertRaises(session.SessionOutputError):
            session.parse_training_session_output(json.dumps(bad_persp), kind=training_kind)


class TrainingBudgetTests(unittest.TestCase):
    def test_minimum_vast_budget_requires_two_controls_plus_one_branch(self):
        compute_only = make_offer(dph_total=0.50, storage_cost=0, inet_down_cost=0, inet_up_cost=0)
        all_costs = make_offer(dph_total=0.50, storage_cost=0.45, inet_down_cost=0.25, inet_up_cost=0.125)
        no_transfer = zero_vast.TransferEstimate(upload_bytes_cap=0, download_bytes_cap=0)
        transfer = zero_vast.TransferEstimate(upload_bytes_cap=1_000_000_000, download_bytes_cap=2_000_000_000)

        def validate(limit, available, offers, estimate):
            runner.validate_minimum_training_budget(
                colab_budget_cu=0.0, colab_balance_cu=None, colab_branch_cu=None,
                vast_budget_usd=limit, available_vast_usd=available, offers=offers,
                estimated_branch_hours=3.0, disk_gb=100, transfer_estimate=estimate,
            )

        # Six hours at $0.50 per hour cost $3 per branch. Adding $0.50 for transfer and
        # $10.50 for seven days of stopped storage (7/30 of $45) brings it to $14.
        for label, offer, estimate, total in (
            ("compute only", compute_only, no_transfer, 9),
            ("compute, transfer and storage", all_costs, transfer, 42),
        ):
            with self.subTest(costs=label, boundary="configured budget short"):
                with self.assertRaisesRegex(ValueError, "budget"):
                    validate(total - 0.01, total, [offer], estimate)
            with self.subTest(costs=label, boundary="shared budget short"):
                with self.assertRaisesRegex(ValueError, "budget"):
                    validate(total, total - 0.01, [offer], estimate)
            with self.subTest(costs=label, boundary="exact"):
                validate(total, total, [offer], estimate)
        validate(0, 0, [], no_transfer)


class LoopTrainingIntegrationTests(unittest.TestCase):
    def setUp(self):
        self._tmp = tempfile.TemporaryDirectory(prefix="minase-loop-phase5-")
        self.addCleanup(self._tmp.cleanup)
        self.root = Path(self._tmp.name)
        self.az, self.parent = build_mini_alphazero_root(self.root, cycles=3)
        zero_vast.prepare_parent_reference(
            alphazero_root=self.az,
            source_series="cycles-rl2-az",
            parent_run_dir=self.parent,
            target_base_dir="cycles-loop-rl3-base-v4",
            last_cycle=3,
        )

    def test_training_coordinator_runs_controls_first_skips_incomplete_and_extends_top_two_without_double_settlement(self):
        shared = ledger.SharedLedger(self.root / "shared-ledger.jsonl")
        run_ledger = ledger.RunLedger(self.root / "run-ledger.jsonl")
        training_kind = kinds.load_kind_file(REPO_ROOT / "scripts/loop/kinds/training.toml")
        training_kind = replace(
            training_kind,
            settings={
                **training_kind.settings,
                "branch_from": 3,
                "cycles_per_branch": 2,
                "replay_buffer_games": 300,
                "control_settings": {**training_kind.settings["control_settings"], "replay_buffer_games": 300},
            },
        )
        offer = make_offer(dph_total=0.50, storage_cost=0.10, inet_down_cost=0.001, inet_up_cost=0.001)

        executed_order: list[str] = []
        eval_calls: list[tuple[str, int, int]] = []
        session_called_when_controls_done: list[bool] = []

        # Scores: control-1 = 20%, control-2 = 24%, b1 = 32% (top 2), b2 = 10% (dropped),
        # b3 = 36% (top 1), b4 = incomplete (only 1 of 2 cycles finished -> never evaluated!), b5 = 29% (3rd -> stays at 100p).
        score_wins = {
            "control-1": 20,
            "control-2": 24,
            "b0001": 32,
            "b0002": 10,
            "b0003": 36,
            "b0005": 29,
        }

        def fake_session():
            session_called_when_controls_done.append(
                set(executed_order) >= {"control-1", "control-2"}
            )
            return [
                ("1", "branch 1", ledger.Diagnosis("c", "1", "r"), {"lr_schedule": "cosine", "lr": 0.01}),
                ("2", "branch 2", ledger.Diagnosis("c", "2", "r"), {"sample_multiplier": 2}),
                ("3", "branch 3", ledger.Diagnosis("c", "3", "r"), {"weight_decay_targets": "weights"}),
            ] if len(session_called_when_controls_done) == 1 else [
                ("4", "branch 4 incomplete", ledger.Diagnosis("c", "4", "r"), {"simulations": 64}),
                ("5", "branch 5 third best", ledger.Diagnosis("c", "5", "r"), {"batch_size": 256, "micro_batch_size": 64}),
            ]

        def fake_rent_branch(branch):
            executed_order.append(branch.branch_id)
            complete = branch.branch_id != "b0004"
            return runner.VastBranchRunResult(
                completed_cycles=2 if complete else 1,
                all_cycles_complete=complete,
                final_network_path=str(self.root / f"{branch.branch_id}.onnx") if complete else None,
                actual_cost_usd=1.25,
                destroyed=True,
                held_reason=None,
            )

        def fake_eval_branch(branch, seed, target_pairs):
            eval_calls.append((branch.branch_id, seed, target_pairs))
            wins = score_wins[branch.branch_id]
            cats = ([4] * wins + [0] * (100 - wins)) * (target_pairs // 100)
            out_dir = self.root / "evals" / branch.branch_id
            saved_dir = out_dir if target_pairs == 100 else self.root / "eval-extensions" / branch.branch_id
            write_pair_records(saved_dir, cats, seed=seed)
            if target_pairs > 100:
                for pair in sorted((saved_dir / "pairs").glob("*.json"))[100:]:
                    pair.replace(out_dir / "pairs" / pair.name)
            return zero_eval.inspect_fixed_eval(out_dir)

        coord = runner.TrainingBranchCoordinator(
            run_name="loop1",
            alphazero_root=self.az,
            commit=COMMIT,
            kind=training_kind,
            run_ledger=run_ledger,
            shared_ledger=shared,
            run_vast_budget_usd=60.0,
            external_rl3_spent_usd=0.0,
            offers_fn=lambda: [offer],
            session_fn=fake_session,
            rent_fn=fake_rent_branch,
            eval_fn=fake_eval_branch,
            max_sessions=2,
        )
        summary = coord.run_all()

        # Controls 1 and 2 ran BEFORE the session was invoked!
        self.assertEqual(executed_order[:2], ["control-1", "control-2"])
        self.assertTrue(all(session_called_when_controls_done))

        # Controls 1 and 2 have distinct generation_seed_offset and train_seed_base, and identical settings!
        c1, c2 = summary.branches["control-1"], summary.branches["control-2"]
        self.assertEqual(c1.settings, training_kind.settings["control_settings"])
        self.assertEqual(c2.settings, training_kind.settings["control_settings"])
        self.assertNotEqual(c1.generation_seed_offset, c2.generation_seed_offset)
        self.assertNotEqual(c1.train_seed_base, c2.train_seed_base)

        # Incomplete b0004 was NEVER evaluated!
        evaluated_ids = [bid for bid, _, _ in eval_calls]
        self.assertNotIn("b0004", evaluated_ids)

        # Every evaluation used the single shared seed block!
        seeds_used = {seed for _, seed, _ in eval_calls}
        self.assertEqual(len(seeds_used), 1)

        # b0002 (10% vs ctrl1 20% on nested wins) was dropped; top 2 beating both controls (b0003=36%, b0001=32%)
        # and control-1 were extended to 400 pairs, while b0005 (29%, 3rd place) stayed at 100 pairs!
        self.assertEqual(summary.branches["b0002"].verdict, "dropped")
        self.assertEqual(summary.extended_branch_ids, ("b0003", "b0001"))
        extended_400 = [bid for bid, _, pairs in eval_calls if pairs == 400]
        self.assertCountEqual(extended_400, ["control-1", "b0003", "b0001"])
        self.assertCountEqual([bid for bid, _, pairs in eval_calls if pairs == 100],
                              ["control-1", "control-2", "b0001", "b0002", "b0003", "b0005"])
        self.assertNotIn(("b0005", next(iter(seeds_used)), 400), eval_calls)

        # All 7 rented branches settled at $1.25 each ($8.75 total), and re-running settlement is idempotent!
        self.assertAlmostEqual(
            shared.available_vast_budget(run_name="loop1", run_budget_usd=60.0, external_rl3_spent_usd=0.0),
            60.0 - 7 * 1.25,
            places=12,
        )
        coord_reload = runner.TrainingBranchCoordinator(
            run_name="loop1",
            alphazero_root=self.az,
            commit=COMMIT,
            kind=training_kind,
            run_ledger=run_ledger,
            shared_ledger=shared,
            run_vast_budget_usd=60.0,
            external_rl3_spent_usd=0.0,
            offers_fn=lambda: [offer],
            session_fn=lambda: [],
            rent_fn=fake_rent_branch,
            eval_fn=fake_eval_branch,
            max_sessions=0,
        )
        coord_reload.reconcile()
        calls_before_reload = eval_calls.copy()
        coord_reload.run_all()
        self.assertEqual(eval_calls, calls_before_reload)
        self.assertAlmostEqual(
            shared.available_vast_budget(run_name="loop1", run_budget_usd=60.0, external_rl3_spent_usd=0.0),
            60.0 - 7 * 1.25,
            places=12,
        )

        # Control verdicts must advance to "screened" (not stay "trained"), and SharedLedger seed spacing
        # after "training-evaluation" must remain 1,000,000 (not 400).
        self.assertEqual(summary.branches["control-1"].verdict, "screened")
        self.assertEqual(summary.branches["control-2"].verdict, "screened")
        eval_seed = next(iter(seeds_used))
        self.assertGreaterEqual(summary.branches["b0001"].train_seed_base - eval_seed, 1_000_000)
        next_seed = shared.allocate_seed("loop1", "post-training-stc")
        self.assertGreaterEqual(next_seed - eval_seed, 1_000_000)
        for branch in summary.branches.values():
            self.assertGreaterEqual(branch.generation_seed_offset, 0)
            self.assertLessEqual(branch.generation_seed_offset, 10**9 - 1_000_000)

    def test_generation_seed_offset_avoids_nas_seed_ledger_intervals_and_stays_under_billion(self):
        occupied = (
            (4_001_000_001, 4_001_005_000),
            (5_002_000_001, 5_002_005_000),
        )
        (self.az / "seed-ledger.jsonl").write_text(
            "".join(
                json.dumps({"name": f"existing-{cycle}-gen", "seed": low - 1,
                            "games": 5000, "low": low, "high": high}) + "\n"
                for cycle, (low, high) in zip((4, 5), occupied, strict=True)
            ),
            encoding="utf-8",
        )
        shared = ledger.SharedLedger(self.root / "shared-high-seed.jsonl")
        shared.append(
            {
                "event_type": "seed_allocated",
                "run_name": "old",
                "measurement_id": "m",
                "seed": 1_500_000_000,
                "span": 1_000_000,
            }
        )
        run_ledger = ledger.RunLedger(self.root / "run-high-seed.jsonl")
        training_kind = kinds.load_kind_file(REPO_ROOT / "scripts/loop/kinds/training.toml")
        training_kind = replace(
            training_kind,
            settings={
                **training_kind.settings,
                "branch_from": 3,
                "cycles_per_branch": 2,
                "control_settings": {**training_kind.settings["control_settings"], "replay_buffer_games": 300},
            },
        )
        coord = runner.TrainingBranchCoordinator(
            run_name="loop2",
            alphazero_root=self.az,
            commit=COMMIT,
            kind=training_kind,
            run_ledger=run_ledger,
            shared_ledger=shared,
            run_vast_budget_usd=60.0,
            external_rl3_spent_usd=0.0,
            offers_fn=lambda: [],
            session_fn=lambda: [],
            rent_fn=lambda _b: None,
            eval_fn=lambda *_a: None,
        )
        coord.run_all()
        c1 = run_ledger.derive_state().training_branches["control-1"]
        self.assertGreaterEqual(c1.generation_seed_offset, 0)
        for cycle in (4, 5):
            low = cycle * 10**9 + c1.generation_seed_offset + 1
            high = low + 1_000_000 - 1
            with self.subTest(cycle=cycle, generated=(low, high)):
                self.assertLess(high, (cycle + 1) * 10**9)
                for used_low, used_high in occupied:
                    self.assertTrue(high < used_low or used_high < low, (used_low, used_high))

    def _build_started_training_loop_runner(self, subdir: str, name: str) -> runner.LoopRunner:
        from scripts.loop.test_loop_phase1 import _git, _init_git_repo

        ws = self.root / subdir
        repo, head = _init_git_repo(ws)
        data_loop = ws / "data-loop"
        run_dir = data_loop / name
        (run_dir / "kinds").mkdir(parents=True)
        for toml_file in (REPO_ROOT / "scripts/loop/kinds").glob("*.toml"):
            text = toml_file.read_text(encoding="utf-8")
            if toml_file.name == "training.toml":
                text = text.replace("branch_from = 100", "branch_from = 3").replace(
                    "cycles_per_branch = 10", "cycles_per_branch = 2"
                ).replace("replay_buffer_games = 24000", "replay_buffer_games = 300")
                self.assertIn("replay_buffer_games = 300", text)
            (run_dir / "kinds" / toml_file.name).write_text(text, encoding="utf-8")
        shutil.copyfile(REPO_ROOT / "scripts/loop/perspectives.md", run_dir / "perspectives.md")
        eval_file = ws / "eval.bin"
        eval_file.write_bytes(b"fixed-eval-weights")
        minase_bin = run_dir / "bin/minase"
        minase_bin.parent.mkdir(parents=True)
        minase_bin.write_text("#!/bin/sh\nexit 0\n", encoding="utf-8")
        minase_bin.chmod(0o755)
        _git(repo, "branch", f"loop/{name}", head)
        (self.az / "src" / f"minase-{head}.tar").write_bytes(b"source-archive" * 100)
        ort_lib = ws / "fake-ort/libonnxruntime.so"
        ort_lib.parent.mkdir(parents=True, exist_ok=True)
        ort_lib.write_bytes(b"fake-ort")
        ld_dirs = []
        for rel in ("trt", "cu13", "cudnn"):
            d = ws / "fake-ld" / rel
            d.mkdir(parents=True, exist_ok=True)
            ld_dirs.append(str(d))
        config = {
            "name": name,
            "deadline": "2099-01-01T00:00:00+00:00",
            "workstation_budget_hours": 100.0,
            "kind_limits": {},
            "bench_cpu": 0,
            "colab_budget_cu": 0.0,
            "colab_gpu": None,
            "vast_budget_usd": 60.0,
            "external_rl3_spent_usd": 0.0,
            "session_budget_usd": 10.0,
            "session_max_time_seconds": 1800,
            "session_max_cost_usd": 2.0,
            "notify_cmd": "/bin/true",
            "alphazero_root": str(self.az),
            "inference_env": {
                "ort_dylib_path": str(ort_lib),
                "required_ld_dirs": ld_dirs,
            },
            "eval_file": str(eval_file),
            "eval_sha256": hashlib.sha256(eval_file.read_bytes()).hexdigest(),
            "hachu_bin": "/bin/true",
            "clock_python": sys.executable,
            "sysfs_cpus_path": "/dev/null",
            "engine_threads": 1,
            "hash_mb": 256,
            "minase_sha256": hashlib.sha256(minase_bin.read_bytes()).hexdigest(),
            "start_commit": head,
        }
        (run_dir / "config.json").write_text(json.dumps(config) + "\n", encoding="utf-8")
        return runner.LoopRunner.load(repo_root=repo, data_loop_dir=data_loop, name=name)

    def test_recovery_before_reservation_keeps_branch_queued(self):
        loop_runner = self._build_started_training_loop_runner("rec-ws", "rec1")

        # Scenario 1: Crash right after intent_vast_create (before SharedLedger reservation & before Vast create)
        # must reconcile cleanly and keep control-1 queued so transient pre-create interruptions remain retryable.
        loop_runner.run_ledger.append(
            {
                "event_type": "training_branch_registered",
                "branch_id": "control-1",
                "settings": loop_runner.kind_defs["training"].settings["control_settings"],
                "generation_seed_offset": 10_000_000,
                "train_seed_base": 1_000_000,
            }
        )
        loop_runner.run_ledger.append(
            {
                "event_type": "intent_vast_create",
                "reservation_id": "rec1:control-1",
                "label": "minase-loop-rec1-control-1",
                "branch_id": "control-1",
            }
        )
        with mock.patch("scripts.vast.zero.zero_vast.check_auth_and_list_instances", return_value=(True, [])):
            loop_runner.reconcile_startup()
        self.assertEqual(loop_runner.run_ledger.derive_state().pending_vast_intents, {})
        self.assertEqual(loop_runner.run_ledger.derive_state().training_branches["control-1"].verdict, "queued")

    def test_recovery_of_stopped_rental_copies_only_branch_and_preserves_it_on_copy_failure(self):
        offer = make_offer(dph_total=2.0, storage_cost=0.36, inet_down_cost=0.01, inet_up_cost=0.01)
        loop_runner = self._build_started_training_loop_runner("rec-ws", "rec1")
        # A stopped instance with started jobs is recovered by a copy of its own branch.
        # on /workspace/az/<label> (NOT /workspace/az which includes the uploaded replay buffer!), enforce
        # and record downloaded bytes in TransferJournal, and MUST NOT destroy if common.copy fails!
        b99_dir = loop_runner.directory / "training/b0099"
        b99_dir.mkdir(parents=True, exist_ok=True)
        from scripts.vast.zero import rental as vast_rental

        b99_journal = vast_rental.TransferJournal(
            b99_dir / "transfers.json",
            zero_vast.TransferTracker(upload_bytes_cap=10_000, download_bytes_cap=10_000),
        )
        b99_journal.save()
        loop_runner.shared_ledger.reserve_vast_budget(
            reservation_id="rec1:b0099",
            run_name="rec1",
            amount_usd=20.0,
            run_budget_usd=60.0,
            external_rl3_spent_usd=0.0,
        )
        loop_runner.run_ledger.append(
            {
                "event_type": "training_branch_registered",
                "branch_id": "b0099",
                "settings": loop_runner.kind_defs["training"].settings["control_settings"],
                "generation_seed_offset": 15_000_000,
                "train_seed_base": 5_000_000,
            }
        )
        loop_runner.run_ledger.append(
            {
                "event_type": "intent_vast_create",
                "reservation_id": "rec1:b0099",
                "label": "minase-loop-rec1-b0099",
                "branch_id": "b0099",
            }
        )
        loop_runner.run_ledger.append(
            {
                "event_type": "training_branch_updated",
                "branch_id": "b0099",
                "verdict": "renting",
                "rental": {
                    "label": "minase-loop-rec1-b0099",
                    "instance_id": 999,
                    "offer": offer,
                    "phase": "network_checked",
                    "jobs_started": True,
                    "started": 1000.0,
                    "stopped_at": 2800.0,
                    "self_stop": 20000,
                    "transfer": {"upload_bytes_cap": 10_000, "download_bytes_cap": 10_000},
                    "quote": {"transfer_cap_usd": 0.10, "total_usd": 20.0},
                },
            }
        )
        unsalvaged_stopped = {"id": 999, "label": "minase-loop-rec1-b0099", "actual_status": "stopped"}
        destroyed_999 = []
        with (
            mock.patch("scripts.vast.zero.zero_vast.check_auth_and_list_instances", return_value=(True, [unsalvaged_stopped])),
            mock.patch("scripts.vast.common.common.copy", side_effect=RuntimeError("copy failed")),
            mock.patch("scripts.vast.common.common.destroy", side_effect=lambda i: destroyed_999.append(i)),
        ):
            loop_runner.reconcile_startup()
        self.assertEqual(loop_runner.status()["status"], "needs_investigation")
        self.assertIn("rec1:b0099", loop_runner.run_ledger.derive_state().pending_vast_intents)
        self.assertEqual(destroyed_999, [])
        # Once common.copy succeeds, recovery copies only /workspace/az/minase-loop-rec1-b0099, accounts downloaded bytes, and destroys 999!
        copied_calls = []

        def fake_copy(inst_id, src, dst):
            copied_calls.append((inst_id, src))
            dst.mkdir(parents=True, exist_ok=True)
            (dst / "artifact.bin").write_bytes(b"x" * 1000)

        # Pre-existing salvage artifact from an earlier rental must NOT be double-charged on stopped copy!
        prior_salvage = b99_dir / "salvage/prior.bin"
        prior_salvage.parent.mkdir(parents=True, exist_ok=True)
        prior_salvage.write_bytes(b"p" * 2500)

        with (
            mock.patch("scripts.vast.zero.zero_vast.check_auth_and_list_instances", return_value=(True, [unsalvaged_stopped])),
            mock.patch("scripts.vast.common.common.copy", side_effect=fake_copy),
            mock.patch("scripts.vast.common.common.destroy", side_effect=lambda i: destroyed_999.append(i)),
            mock.patch("time.time", return_value=4600.0),
        ):
            loop_runner.reconcile_startup()
        self.assertEqual(copied_calls, [(999, "/workspace/az/minase-loop-rec1-b0099")])
        self.assertEqual(destroyed_999, [999])
        reloaded_j = vast_rental.TransferJournal.load(b99_dir / "transfers.json")
        self.assertEqual(reloaded_j.tracker.downloaded, 1000)
        self.assertEqual((b99_dir / "salvage/prior.bin").read_bytes(), b"p" * 2500)
        self.assertEqual((b99_dir / "salvage/artifact.bin").read_bytes(), b"x" * 1000)
        self.assertEqual(loop_runner.run_ledger.derive_state().pending_vast_intents, {})
        self.assertAlmostEqual(loop_runner.status()["remaining_vast_usd"], 58.97499999, places=12)

    def test_unreadable_transfer_journal_after_jobs_start_keeps_shared_budget_reservation_open(self):
        from scripts.vast.zero import rental as vast_rental

        offer = make_offer(dph_total=1.0, storage_cost=0.36, inet_down_cost=1.0, inet_up_cost=1.0)
        training_kind = self._training_kind_for_small_series()
        run_name = "ledger-missing-totals"
        shared = ledger.SharedLedger(self.root / "shared-missing-totals.jsonl")
        run_ledger = ledger.RunLedger(self.root / "run-missing-totals.jsonl")
        branch_dir = self.root / "branch-dir-missing-totals"
        missing_totals_payload = json.dumps({"upload_bytes_cap": 125_000_000, "download_bytes_cap": 125_000_000})
        salvage_calls = []
        stopped_ids = []
        destroyed_ids = []
        notifications = []

        class FakeRemote:
            def __init__(self, _host, _port, journal):
                self.journal = journal

            def shell(self, _command, **_kwargs):
                return ""

            def upload(self, paths, _destination, **_kwargs):
                self.journal.record("upload", sum(path.stat().st_size for path in paths))

            def upload_replay(self, _root, paths, **_kwargs):
                self.journal.record("upload", sum(path.stat().st_size for path in paths))

            def salvage(self, _root, _destination, _label):
                salvage_calls.append("salvage")

        def corrupt_worker(command, **_kwargs):
            (branch_dir / "transfers.json").write_text(missing_totals_payload, encoding="utf-8")
            return subprocess.CompletedProcess(command, 1)

        def rent_via_real_run_branch(branch):
            res = vast_rental.run_branch(
                repo=REPO_ROOT,
                root=self.az,
                directory=branch_dir,
                commit=COMMIT,
                kind=training_kind.settings,
                branch=branch,
                harness=Path("/bin/true"),
                record=lambda info: run_ledger.append(
                    {"event_type": "training_branch_updated", "branch_id": branch.branch_id, "rental": info.copy()}
                ),
                notify=notifications.append,
                run_deadline=100_000,
                may_continue=lambda: True,
            )
            return runner.VastBranchRunResult(**res)

        coord = runner.TrainingBranchCoordinator(
            run_name=run_name,
            alphazero_root=self.az,
            commit=COMMIT,
            kind=training_kind,
            run_ledger=run_ledger,
            shared_ledger=shared,
            run_vast_budget_usd=60.0,
            external_rl3_spent_usd=0.0,
            offers_fn=lambda: [offer],
            session_fn=lambda: [],
            rent_fn=rent_via_real_run_branch,
            eval_fn=lambda *_args: (_ for _ in ()).throw(AssertionError("must not evaluate held branch")),
            can_rent=lambda: True,
        )
        with (
            mock.patch.object(zero_vast, "check_auth_and_list_instances", return_value=(True, [])),
            mock.patch.object(vast_rental.time, "time", return_value=1_000.0),
            mock.patch("scripts.vast.common.common.create", return_value=701),
            mock.patch("scripts.vast.common.common.wait_running"),
            mock.patch("scripts.vast.common.common.ssh_address", return_value=("127.0.0.1", 2222)),
            mock.patch("scripts.vast.common.common.wait_ssh"),
            mock.patch("scripts.vast.common.common.instance", return_value={"end_date": 100_000, "actual_status": "running"}),
            mock.patch("scripts.vast.common.common.stop", side_effect=stopped_ids.append),
            mock.patch("scripts.vast.common.common.destroy", side_effect=destroyed_ids.append),
            mock.patch.object(vast_rental, "Remote", FakeRemote),
            mock.patch.object(vast_rental.subprocess, "run", side_effect=corrupt_worker),
        ):
            coord.run_all()

        reservation_id = f"{run_name}:control-1"
        reservations = shared._reservations()
        self.assertIn(reservation_id, reservations)
        owner, reserved_amount, settled_actual = reservations[reservation_id]
        self.assertEqual(owner, run_name)
        self.assertGreater(reserved_amount, 0.0)
        self.assertIsNone(settled_actual)
        self.assertAlmostEqual(
            shared.available_vast_budget(
                run_name=run_name, run_budget_usd=60.0, external_rl3_spent_usd=0.0,
            ),
            60.0 - reserved_amount,
            places=12,
        )
        state = run_ledger.derive_state()
        self.assertIn(reservation_id, state.pending_vast_intents)
        self.assertEqual(state.training_branches["control-1"].verdict, "held")
        self.assertEqual(salvage_calls, [])
        self.assertEqual(stopped_ids, [701])
        self.assertEqual(destroyed_ids, [])
        self.assertGreaterEqual(len(notifications), 1)

    def test_startup_recovery_after_jobs_start_with_unreadable_transfer_journal_stops_without_salvage_or_settlement(self):
        offer = make_offer(dph_total=2.0, storage_cost=0.36, inet_down_cost=0.01, inet_up_cost=0.01)
        missing_totals_payload = json.dumps({"upload_bytes_cap": 10_000, "download_bytes_cap": 10_000})
        real_subprocess_run = subprocess.run
        for idx, status_name in enumerate(("running", "stopped")):
            with self.subTest(instance_status=status_name):
                ws_name = f"rec-after-{status_name}"
                run_name = f"recafter{status_name[0]}"
                loop_runner = self._build_started_training_loop_runner(ws_name, run_name)
                loop_runner.config["notify_cmd"] = "/bin/notify-stub"
                notifications = []

                def intercept_notify(args, *pargs, **kwargs):
                    if args and args[0] == "/bin/notify-stub":
                        notifications.append(args[1])
                        return subprocess.CompletedProcess(args, 0, "", "")
                    return real_subprocess_run(args, *pargs, **kwargs)

                branch_dir = loop_runner.directory / "training/b0001"
                branch_dir.mkdir(parents=True, exist_ok=True)
                (branch_dir / "transfers.json").write_text(missing_totals_payload, encoding="utf-8")

                reservation_id = f"{run_name}:b0001"
                label = f"minase-loop-{run_name}-b0001"
                instance_id = 800 + idx
                loop_runner.shared_ledger.reserve_vast_budget(
                    reservation_id=reservation_id,
                    run_name=run_name,
                    amount_usd=20.0,
                    run_budget_usd=60.0,
                    external_rl3_spent_usd=0.0,
                )
                loop_runner.run_ledger.append(
                    {
                        "event_type": "training_branch_registered",
                        "branch_id": "b0001",
                        "settings": loop_runner.kind_defs["training"].settings["control_settings"],
                        "generation_seed_offset": 15_000_000,
                        "train_seed_base": 5_000_000,
                    }
                )
                loop_runner.run_ledger.append(
                    {
                        "event_type": "intent_vast_create",
                        "reservation_id": reservation_id,
                        "label": label,
                        "branch_id": "b0001",
                    }
                )
                loop_runner.run_ledger.append(
                    {
                        "event_type": "training_branch_updated",
                        "branch_id": "b0001",
                        "verdict": "renting",
                        "rental": {
                            "label": label,
                            "instance_id": instance_id,
                            "offer": offer,
                            "phase": "network_checked",
                            "jobs_started": True,
                            "started": 1000.0,
                            **({"stopped_at": 2800.0} if status_name == "stopped" else {}),
                            "self_stop": 20000,
                            "transfer": {"upload_bytes_cap": 10_000, "download_bytes_cap": 10_000},
                            "quote": {"transfer_cap_usd": 0.10, "total_usd": 20.0},
                        },
                    }
                )
                stopped_ids = []
                destroyed_ids = []
                salvage_calls = []
                live_instance = {"id": instance_id, "label": label, "actual_status": status_name}
                with (
                    mock.patch("scripts.vast.zero.zero_vast.check_auth_and_list_instances", return_value=(True, [live_instance])),
                    mock.patch("scripts.vast.common.common.copy", side_effect=lambda *a, **k: salvage_calls.append(("copy", a))),
                    mock.patch("scripts.vast.common.common.ssh_address", side_effect=lambda *a, **k: salvage_calls.append(("ssh", a)) or ("127.0.0.1", 2222)),
                    mock.patch("scripts.vast.zero.rental.Remote.salvage", side_effect=lambda *a, **k: salvage_calls.append(("remote_salvage", a))),
                    mock.patch("scripts.vast.common.common.stop", side_effect=stopped_ids.append),
                    mock.patch("scripts.vast.common.common.destroy", side_effect=destroyed_ids.append),
                    mock.patch.object(runner.subprocess, "run", side_effect=intercept_notify),
                    mock.patch("time.time", return_value=4600.0),
                ):
                    loop_runner.reconcile_startup()

                self.assertEqual(salvage_calls, [])
                self.assertEqual(stopped_ids, [instance_id] if status_name == "running" else [])
                self.assertEqual(destroyed_ids, [])
                self.assertGreaterEqual(len(notifications), 1)
                status = loop_runner.status()
                self.assertEqual(status["status"], "needs_investigation")
                self.assertEqual(status["vast_reserved_usd"], 20.0)
                self.assertEqual(status["vast_spent_usd"], 0.0)
                self.assertAlmostEqual(status["remaining_vast_usd"], 40.0, places=12)
                self.assertIn(reservation_id, loop_runner.run_ledger.derive_state().pending_vast_intents)

    def test_startup_recovery_before_jobs_start_with_unreadable_transfer_journal_deletes_and_settles_at_transfer_cap(self):
        offer = make_offer(dph_total=2.0, storage_cost=0.36, inet_down_cost=100.0, inet_up_cost=100.0)
        missing_totals_payload = json.dumps({"upload_bytes_cap": 10_000, "download_bytes_cap": 10_000})
        loop_runner = self._build_started_training_loop_runner("rec-before-missing", "recbefore")
        branch_dir = loop_runner.directory / "training/b0001"
        branch_dir.mkdir(parents=True, exist_ok=True)
        (branch_dir / "transfers.json").write_text(missing_totals_payload, encoding="utf-8")

        reservation_id = "recbefore:b0001"
        label = "minase-loop-recbefore-b0001"
        instance_id = 850
        loop_runner.shared_ledger.reserve_vast_budget(
            reservation_id=reservation_id,
            run_name="recbefore",
            amount_usd=20.0,
            run_budget_usd=60.0,
            external_rl3_spent_usd=0.0,
        )
        loop_runner.run_ledger.append(
            {
                "event_type": "training_branch_registered",
                "branch_id": "b0001",
                "settings": loop_runner.kind_defs["training"].settings["control_settings"],
                "generation_seed_offset": 15_000_000,
                "train_seed_base": 5_000_000,
            }
        )
        loop_runner.run_ledger.append(
            {
                "event_type": "intent_vast_create",
                "reservation_id": reservation_id,
                "label": label,
                "branch_id": "b0001",
            }
        )
        loop_runner.run_ledger.append(
            {
                "event_type": "training_branch_updated",
                "branch_id": "b0001",
                "verdict": "renting",
                "rental": {
                    "label": label,
                    "instance_id": instance_id,
                    "offer": offer,
                    "phase": "network_checked",
                    "jobs_started": False,
                    "started": 1000.0,
                    "self_stop": 20000,
                    "transfer": {"upload_bytes_cap": 10_000, "download_bytes_cap": 10_000},
                    "quote": {"transfer_cap_usd": 0.25, "total_usd": 20.0},
                },
            }
        )
        salvage_calls = []
        stopped_ids = []
        destroyed_ids = []
        live_instance = {"id": instance_id, "label": label, "actual_status": "running"}
        with (
            mock.patch("scripts.vast.zero.zero_vast.check_auth_and_list_instances", return_value=(True, [live_instance])),
            mock.patch("scripts.vast.common.common.copy", side_effect=lambda *a, **k: salvage_calls.append(("copy", a))),
            mock.patch("scripts.vast.zero.rental.Remote.salvage", side_effect=lambda *a, **k: salvage_calls.append(("remote_salvage", a))),
            mock.patch("scripts.vast.common.common.stop", side_effect=stopped_ids.append),
            mock.patch("scripts.vast.common.common.destroy", side_effect=destroyed_ids.append),
            mock.patch("time.time", return_value=4600.0),
        ):
            loop_runner.reconcile_startup()

        self.assertEqual(salvage_calls, [])
        self.assertEqual(stopped_ids, [instance_id])
        self.assertEqual(destroyed_ids, [instance_id])
        status = loop_runner.status()
        # 1 hour running at $2.00/h + 0 hours stopped + $0.25 reserved transfer cap = $2.25.
        self.assertEqual(status["vast_reserved_usd"], 0.0)
        self.assertAlmostEqual(status["vast_spent_usd"], 2.25, places=12)
        self.assertAlmostEqual(status["remaining_vast_usd"], 57.75, places=12)
        self.assertEqual(loop_runner.run_ledger.derive_state().pending_vast_intents, {})

    def test_startup_recovery_of_already_salvaged_rental_deletes_and_settles_at_cap_despite_corrupt_journal(self):
        offer = make_offer(dph_total=2.0, storage_cost=0.36, inet_down_cost=0.01, inet_up_cost=0.01)
        loop_runner = self._build_started_training_loop_runner("rec-salvaged-corrupt", "recsalv")
        branch_dir = loop_runner.directory / "training/control-2"
        branch_dir.mkdir(parents=True, exist_ok=True)
        (branch_dir / "transfers.json").write_text("{corrupt-json", encoding="utf-8")
        loop_runner.shared_ledger.reserve_vast_budget(
            reservation_id="recsalv:control-2",
            run_name="recsalv",
            amount_usd=20.0,
            run_budget_usd=60.0,
            external_rl3_spent_usd=0.0,
        )
        loop_runner.run_ledger.append(
            {
                "event_type": "training_branch_registered",
                "branch_id": "control-2",
                "settings": loop_runner.kind_defs["training"].settings["control_settings"],
                "generation_seed_offset": 11_000_000,
                "train_seed_base": 2_000_000,
            }
        )
        loop_runner.run_ledger.append(
            {
                "event_type": "intent_vast_create",
                "reservation_id": "recsalv:control-2",
                "label": "minase-loop-recsalv-control-2",
                "branch_id": "control-2",
            }
        )
        loop_runner.run_ledger.append(
            {
                "event_type": "training_branch_updated",
                "branch_id": "control-2",
                "verdict": "renting",
                "rental": {
                    "label": "minase-loop-recsalv-control-2",
                    "instance_id": 905,
                    "offer": offer,
                    "phase": "salvaged",
                    "jobs_started": True,
                    "started": 1000.0,
                    "stopped_at": 4600.0,
                    "self_stop": 20000,
                    "quote": {"transfer_cap_usd": 0.10, "total_usd": 20.0},
                },
            }
        )
        destroyed_ids = []
        stopped_instance = {"id": 905, "label": "minase-loop-recsalv-control-2", "actual_status": "stopped"}
        with (
            mock.patch("scripts.vast.zero.zero_vast.check_auth_and_list_instances", return_value=(True, [stopped_instance])),
            mock.patch("scripts.vast.common.common.copy", side_effect=AssertionError("must not copy salvaged instance")),
            mock.patch("scripts.vast.common.common.ssh_address", side_effect=AssertionError("must not SSH into salvaged instance")),
            mock.patch("scripts.vast.common.common.destroy", side_effect=lambda i: destroyed_ids.append(i)),
            mock.patch("time.time", return_value=40600.0),
        ):
            loop_runner.reconcile_startup()
        self.assertEqual(destroyed_ids, [905])
        self.assertAlmostEqual(loop_runner.status()["remaining_vast_usd"], 57.40)

    def test_recovery_deletes_salvaged_stopped_rental_without_ssh_and_settles_cost(self):
        offer = make_offer(dph_total=2.0, storage_cost=0.36, inet_down_cost=0.01, inet_up_cost=0.01)
        loop_runner = self._build_started_training_loop_runner("rec-ws", "rec1")
        loop_runner.shared_ledger.reserve_vast_budget(
            reservation_id="rec1:control-2",
            run_name="rec1",
            amount_usd=20.0,
            run_budget_usd=60.0,
            external_rl3_spent_usd=0.0,
        )
        loop_runner.run_ledger.append(
            {
                "event_type": "training_branch_registered",
                "branch_id": "control-2",
                "settings": loop_runner.kind_defs["training"].settings["control_settings"],
                "generation_seed_offset": 11_000_000,
                "train_seed_base": 2_000_000,
            }
        )
        loop_runner.run_ledger.append(
            {
                "event_type": "intent_vast_create",
                "reservation_id": "rec1:control-2",
                "label": "minase-loop-rec1-control-2",
                "branch_id": "control-2",
            }
        )
        loop_runner.run_ledger.append(
            {
                "event_type": "training_branch_updated",
                "branch_id": "control-2",
                "verdict": "renting",
                "rental": {
                    "label": "minase-loop-rec1-control-2",
                    "instance_id": 901,
                    "offer": offer,
                    "phase": "salvaged",
                    "started": 1000.0,
                    "stopped_at": 4600.0,  # 1h running ($2.00), stopped afterwards ($0.05/h disk)
                    "self_stop": 20000,
                    "quote": {"transfer_cap_usd": 0.10, "total_usd": 20.0},
                },
            }
        )
        destroyed_ids = []
        stopped_instance = {"id": 901, "label": "minase-loop-rec1-control-2", "actual_status": "stopped"}
        with (
            mock.patch("scripts.vast.zero.zero_vast.check_auth_and_list_instances", return_value=(True, [stopped_instance])),
            mock.patch("scripts.vast.common.common.ssh_address", side_effect=AssertionError("must not SSH into stopped salvaged instance")),
            mock.patch("scripts.vast.common.common.stop"),
            mock.patch("scripts.vast.common.common.destroy", side_effect=lambda i: destroyed_ids.append(i)),
            mock.patch("time.time", return_value=40600.0),  # 10h stopped -> $0.50 disk, NOT 10h * $2.00!
        ):
            loop_runner.reconcile_startup()
        self.assertEqual(destroyed_ids, [901])
        # One hour running, ten hours of disk charges, and the recorded transfer cap: $2.60.
        self.assertAlmostEqual(loop_runner.status()["remaining_vast_usd"], 57.40)

    def test_finish_settles_manually_deleted_rental_and_clears_intent(self):
        offer = make_offer(dph_total=2.0, storage_cost=0.36, inet_down_cost=0.01, inet_up_cost=0.01)
        loop_runner = self._build_started_training_loop_runner("rec-ws", "rec1")
        loop_runner.shared_ledger.reserve_vast_budget(
            reservation_id="rec1:b0001",
            run_name="rec1",
            amount_usd=20.0,
            run_budget_usd=60.0,
            external_rl3_spent_usd=0.0,
        )
        loop_runner.run_ledger.append(
            {
                "event_type": "training_branch_registered",
                "branch_id": "b0001",
                "settings": loop_runner.kind_defs["training"].settings["control_settings"],
                "generation_seed_offset": 12_000_000,
                "train_seed_base": 3_000_000,
            }
        )
        loop_runner.run_ledger.append(
            {
                "event_type": "intent_vast_create",
                "reservation_id": "rec1:b0001",
                "label": "minase-loop-rec1-b0001",
                "branch_id": "b0001",
            }
        )
        loop_runner.run_ledger.append(
            {
                "event_type": "training_branch_updated",
                "branch_id": "b0001",
                "verdict": "renting",
                "rental": {
                    "label": "minase-loop-rec1-b0001",
                    "instance_id": 902,
                    "offer": offer,
                    "phase": "salvaged",
                    "started": 1000.0,
                    "stopped_at": 2800.0,
                    "self_stop": 20000,
                    "quote": {"transfer_cap_usd": 0.10, "total_usd": 20.0},
                },
            }
        )
        loop_runner.run_ledger.append({"event_type": "run_status", "status": "needs_investigation", "reason": "auth expired"})
        with (
            mock.patch("scripts.vast.zero.zero_vast.check_auth_and_list_instances", return_value=(True, [])),
            mock.patch("time.time", return_value=6400.0),
        ):
            loop_runner.finish()
        self.assertEqual(loop_runner.run_ledger.derive_state().run_status, "completed")
        self.assertEqual(loop_runner.run_ledger.derive_state().pending_vast_intents, {})
        self.assertAlmostEqual(
            loop_runner.shared_ledger.available_vast_budget(
                run_name="rec1", run_budget_usd=60, external_rl3_spent_usd=0,
            ),
            58.85,
        )

    def test_harness_tampering_after_rental_stops_before_training_evaluation(self):
        lr = self._build_started_training_loop_runner("guard-eval-ws", "guard-eval")
        for kind in ("strength", "speed", "cleanup"):
            lr.run_ledger.append({"event_type": "kind_completed", "kind": kind, "decision": "empty"})
        bin_dir = self.root / "guard-eval-bin"
        bin_dir.mkdir()
        evaluation_started = self.root / "evaluation-started"
        for name, script in (
            ("ps", "exit 0"),
            ("lscpu", "printf '0,0\\n0,1\\n0,2\\n0,3\\n'"),
            ("compute", f"touch '{evaluation_started}'; exit 1"),
        ):
            command = bin_dir / name
            command.write_text(f"#!/bin/sh\n{script}\n", encoding="utf-8")
            command.chmod(0o755)

        pinned = lr.directory / "bin/minase"
        network = self.root / "trained.onnx"
        network.write_bytes(b"trained network")

        def rent_branch(*, branch, **_kwargs):
            if branch.branch_id == "control-2":
                pinned.write_bytes(pinned.read_bytes() + b"\n# mismatch\n")
            return dict(completed_cycles=2, all_cycles_complete=True, final_network_path=str(network),
                        actual_cost_usd=1.0, destroyed=True, held_reason=None)

        with (
            mock.patch.dict(os.environ, {"PATH": str(bin_dir) + os.pathsep + os.environ["PATH"]}),
            mock.patch("scripts.vast.zero.zero_vast.check_auth_and_list_instances", return_value=(True, [])),
            mock.patch("scripts.vast.zero.rental.list_offers", return_value=[make_offer()]),
            mock.patch("scripts.vast.zero.rental.run_branch", side_effect=rent_branch),
        ):
            try:
                lr.run()
            except subprocess.CalledProcessError:
                self.assertFalse(evaluation_started.exists(), "evaluation started with a mismatched harness")
                raise
        self.assertFalse(evaluation_started.exists())
        status = lr.status()
        self.assertEqual(status["status"], "needs_investigation")
        self.assertIn("pinned minase SHA-256", status["status_reason"] or "")

    def test_pinned_harness_tampering_blocks_training_at_startup(self):
        loop_runner = self._build_started_training_loop_runner("guard-ws", "guard1")

        # Mark earlier kinds completed so run() enters training directly.
        for early in ("strength", "speed", "cleanup"):
            loop_runner.run_ledger.append({"event_type": "kind_completed", "kind": early, "decision": "empty"})

        # 1. Tampered pinned minase binary must stop training before renting or evaluating!
        pinned = loop_runner.directory / "bin/minase"
        pinned.write_bytes(pinned.read_bytes() + b"\n# tampered\n")
        with (
            self._no_external_measurement(),
            mock.patch("scripts.vast.zero.zero_vast.check_auth_and_list_instances", return_value=(True, [])),
            mock.patch("scripts.vast.zero.rental.list_offers", side_effect=AssertionError("rental must not start")),
        ):
            loop_runner.run()
        self.assertEqual(loop_runner.run_ledger.derive_state().run_status, "needs_investigation")
        self.assertIn("SHA-256", loop_runner.run_ledger.derive_state().status_reason)

    def _no_external_measurement(self, bin_dir=None):
        if bin_dir is None:
            bin_dir = self.root / "fake-ps"
            bin_dir.mkdir()
        ps = bin_dir / "ps"
        ps.write_text("#!/bin/sh\nexit 0\n", encoding="utf-8")
        ps.chmod(0o755)
        return mock.patch.dict(os.environ, {"PATH": str(bin_dir) + os.pathsep + os.environ["PATH"]})

    def test_training_sessions_that_commit_are_rejected_before_branch_registration(self):
        offer = make_offer(dph_total=0.5, storage_cost=0.1, inet_down_cost=0.001, inet_up_cost=0.001)
        loop_runner = self._build_started_training_loop_runner("guard-ws", "guard1")
        for early in ("strength", "speed", "cleanup"):
            loop_runner.run_ledger.append({"event_type": "kind_completed", "kind": early, "decision": "empty"})

        def committing_omp(*, worktree, **_kwargs):
            from scripts.loop.test_loop_phase1 import _git

            (worktree / "sneaky.txt").write_text("bad\n", encoding="utf-8")
            _git(worktree, "add", "sneaky.txt")
            _git(worktree, "commit", "-m", "chore: sneaky")
            return session.SessionResult(
                output=session.TrainingSessionOutput(
                    outcome="submit",
                    branches=(
                        session.TrainingSubmission(
                            perspective="1",
                            claim="sneaky branch",
                            diagnosis=ledger.Diagnosis("c", "1", "r"),
                            settings={"sample_multiplier": 2},
                        ),
                    ),
                    reason=None,
                    out_of_scope_ideas=None,
                ),
                cost_usd=0.10,
                failure=None,
                cost_verified=True,
            )

        def fake_run_branch(*, branch, **_kwargs):
            bid = branch.branch_id
            out_dir = loop_runner.directory / "training" / bid / "evaluation"
            # SharedLedger allocates 1_000_000 for control-1 train seed, 2_000_000 for control-2 train seed,
            # and 3_000_000 (or current allocated seed) for training-evaluation; write records lazily on eval
            # or use the seed allocated for "training-evaluation".
            net_file = self.root / f"{bid}.onnx"
            net_file.write_bytes(b"onnx")
            return {
                "completed_cycles": 2,
                "all_cycles_complete": True,
                "final_network_path": str(net_file),
                "actual_cost_usd": 1.0,
                "destroyed": True,
                "held_reason": None,
            }

        def fake_minase_eval_script():
            minase_bin = loop_runner.directory / "bin/minase"
            minase_bin.write_text(
                f"#!{sys.executable}\n"
                "import json, pathlib, sys\n"
                "args = sys.argv[1:]\n"
                "if '--run-dir' in args:\n"
                "    run_dir = pathlib.Path(args[args.index('--run-dir') + 1])\n"
                "    seed = int(args[args.index('--seed') + 1])\n"
                "    pairs = int(args[args.index('--pairs') + 1])\n"
                "    (run_dir / 'pairs').mkdir(parents=True, exist_ok=True)\n"
                "    opts = [o.split('=', 1) for o in [args[i + 1] for i, a in enumerate(args) if a == '--candidate-option']]\n"
                "    nn_path = dict(opts)['NnModel']\n"
                "    import hashlib\n"
                "    nn_sha = hashlib.sha256(pathlib.Path(nn_path).read_bytes()).hexdigest()\n"
                "    (run_dir / 'manifest.json').write_text(json.dumps({"
                "'seed': seed, 'rules_source': 'lishogi', 'max_ply': 4096, 'mode': {'kind': 'elo', 'pairs': pairs}, "
                "'candidate': {'identity': {'kind': 'commit', 'hash': args[args.index('--candidate') + 1].removeprefix('commit:')}, "
                "'options': opts, 'limit': {'nodes': 800}, 'network_sha256': nn_sha}, "
                "'baseline': {'identity': {'kind': 'commit', 'hash': args[args.index('--baseline') + 1].removeprefix('commit:')}, "
                "'limit': {'nodes': 500}}"
                "}))\n"
                "    (run_dir / 'invocations.json').write_text(json.dumps([{'target_pairs': pairs}]))\n"
                "    (run_dir / 'summary.json').write_text(json.dumps({'active_wall_time_ns': 1000, 'interrupted': False, 'invocation_active': False}))\n"
                "    for i in range(1, pairs + 1):\n"
                "        cat = 4 if i <= 20 else 0\n"
                "        term = {'kind': 'adjudicated_win', 'winner': 'black', 'reason': 'royal_capture'}\n"
                "        pair = {'pair_number': i, 'category': cat, 'opening': {'seed': seed + i, 'moves': []}, 'games': [{'termination': term}, {'termination': term}]}\n"
                "        (run_dir / 'pairs' / f'{i:020d}.json').write_text(json.dumps(pair))\n",
                encoding="utf-8",
            )
            minase_bin.chmod(0o755)
            loop_runner.config["minase_sha256"] = hashlib.sha256(minase_bin.read_bytes()).hexdigest()

        fake_minase_eval_script()
        # Fake `compute` wrapper on PATH that executes its remaining arguments directly.
        fake_bin = self.root / "fake-bin"
        fake_bin.mkdir()
        (fake_bin / "compute").write_text("#!/bin/sh\nexec \"$@\"\n", encoding="utf-8")
        (fake_bin / "compute").chmod(0o755)

        with (
            self._no_external_measurement(fake_bin),
            mock.patch("scripts.vast.zero.zero_vast.check_auth_and_list_instances", return_value=(True, [])),
            mock.patch("scripts.vast.zero.rental.list_offers", return_value=[offer]),
            mock.patch("scripts.vast.zero.rental.run_branch", side_effect=fake_run_branch),
            mock.patch("scripts.loop.session.run_omp_session", side_effect=committing_omp),
        ):
            loop_runner.run()

        final_state = loop_runner.run_ledger.derive_state()
        # Only control-1 and control-2 exist; b0001 from the committing session was rejected, and after 2 failures training disabled.
        self.assertEqual(set(final_state.training_branches.keys()), {"control-1", "control-2"})
        self.assertIn("training", final_state.disabled_kinds)

    def _training_kind_for_small_series(self):
        training_kind = kinds.load_kind_file(REPO_ROOT / "scripts/loop/kinds/training.toml")
        return replace(
            training_kind,
            settings={
                **training_kind.settings,
                "branch_from": 3,
                "cycles_per_branch": 2,
                "control_settings": {**training_kind.settings["control_settings"], "replay_buffer_games": 300},
            },
        )

    def test_vast_disabled_still_evaluates_trained_branches(self):
        shared = ledger.SharedLedger(self.root / "shared-disabled.jsonl")
        run_ledger = ledger.RunLedger(self.root / "run-disabled.jsonl")
        training_kind = self._training_kind_for_small_series()
        # Pre-populate two trained controls and one trained candidate with no pending rental intents.
        for bid, wins in (("control-1", 20), ("control-2", 24), ("b0001", 35)):
            run_ledger.append(
                {
                    "event_type": "training_branch_registered",
                    "branch_id": bid,
                    "settings": training_kind.settings["control_settings"],
                    "generation_seed_offset": 10_000_000 + wins * 1_000_000,
                    "train_seed_base": 1_000_000 + wins,
                    "verdict": "trained",
                    "final_network_path": str(self.root / f"{bid}.onnx"),
                }
            )
        run_ledger.append({"event_type": "vast_rental_disabled", "reason": "Vast authentication expired"})

        eval_calls = []

        def fake_eval(branch, seed, pairs):
            eval_calls.append((branch.branch_id, pairs))
            wins = {"control-1": 20, "control-2": 24, "b0001": 35}[branch.branch_id]
            scale = pairs // 100
            out_dir = self.root / "eval-disabled" / f"{branch.branch_id}-{pairs}"
            write_pair_records(out_dir, [4] * (wins * scale) + [0] * ((100 - wins) * scale), seed=seed)
            return zero_eval.inspect_fixed_eval(out_dir)

        coord = runner.TrainingBranchCoordinator(
            run_name="loop-dis",
            alphazero_root=self.az,
            commit=COMMIT,
            kind=training_kind,
            run_ledger=run_ledger,
            shared_ledger=shared,
            run_vast_budget_usd=60.0,
            external_rl3_spent_usd=0.0,
            offers_fn=lambda: (_ for _ in ()).throw(AssertionError("must not query offers when vast disabled")),
            session_fn=lambda: (_ for _ in ()).throw(AssertionError("must not launch session when vast disabled")),
            rent_fn=lambda _b: (_ for _ in ()).throw(AssertionError("must not rent when vast disabled")),
            eval_fn=fake_eval,
            can_rent=lambda: True,
        )
        summary = coord.run_all()
        self.assertEqual(summary.extended_branch_ids, ("b0001",))
        self.assertEqual(summary.branches["b0001"].verdict, "ranked")

    def test_training_session_needs_user_stops_before_ranking(self):
        shared = ledger.SharedLedger(self.root / "shared-needs-user.jsonl")
        training_kind = self._training_kind_for_small_series()
        run_ledger2 = ledger.RunLedger(self.root / "run-needs-user.jsonl")
        for bid in ("control-1", "control-2", "b0001"):
            run_ledger2.append(
                {
                    "event_type": "training_branch_registered",
                    "branch_id": bid,
                    "settings": training_kind.settings["control_settings"],
                    "generation_seed_offset": 40_000_000,
                    "train_seed_base": 2_000_000,
                    "verdict": "trained",
                    "final_network_path": str(self.root / f"{bid}.onnx"),
                }
            )
        eval_calls2 = []

        def fake_eval2(branch, seed, pairs):
            eval_calls2.append((branch.branch_id, pairs))
            wins = {"control-1": 20, "control-2": 24, "b0001": 35}[branch.branch_id]
            scale = pairs // 100
            out_dir = self.root / "eval-nu" / f"{branch.branch_id}-{pairs}"
            write_pair_records(out_dir, [4] * (wins * scale) + [0] * ((100 - wins) * scale), seed=seed)
            return zero_eval.inspect_fixed_eval(out_dir)

        def needs_user_session():
            run_ledger2.append({"event_type": "run_status", "status": "needs_investigation", "reason": "needs user"})
            return []

        coord2 = runner.TrainingBranchCoordinator(
            run_name="loop-nu",
            alphazero_root=self.az,
            commit=COMMIT,
            kind=training_kind,
            run_ledger=run_ledger2,
            shared_ledger=shared,
            run_vast_budget_usd=60.0,
            external_rl3_spent_usd=0.0,
            offers_fn=lambda: [],
            session_fn=needs_user_session,
            rent_fn=lambda _b: None,
            eval_fn=fake_eval2,
            can_rent=lambda: True,
        )
        coord2.run_all()
        self.assertEqual([call for call in eval_calls2 if call[1] == 400], [])
        self.assertEqual(run_ledger2.derive_state().run_status, "needs_investigation")

    def test_unconfirmed_training_rental_deletion_stops_before_ranking(self):
        shared = ledger.SharedLedger(self.root / "shared-pending-intent.jsonl")
        training_kind = self._training_kind_for_small_series()
        run_ledger3 = ledger.RunLedger(self.root / "run-pending-intent.jsonl")
        for bid in ("control-1", "control-2", "b0001"):
            run_ledger3.append(
                {
                    "event_type": "training_branch_registered",
                    "branch_id": bid,
                    "settings": training_kind.settings["control_settings"],
                    "generation_seed_offset": 50_000_000,
                    "train_seed_base": 3_000_000,
                    "verdict": "trained",
                    "final_network_path": str(self.root / f"{bid}.onnx"),
                }
            )
        run_ledger3.append(
            {
                "event_type": "training_branch_registered",
                "branch_id": "b0002",
                "settings": training_kind.settings["control_settings"],
                "generation_seed_offset": 51_000_000,
                "train_seed_base": 3_000_001,
                "verdict": "queued",
            }
        )
        offer = make_offer(dph_total=0.5, storage_cost=0.1, inet_down_cost=0.001, inet_up_cost=0.001)
        eval_calls3 = []

        def fake_eval3(branch, seed, pairs):
            eval_calls3.append((branch.branch_id, pairs))
            wins = {"control-1": 20, "control-2": 24, "b0001": 35}[branch.branch_id]
            scale = pairs // 100
            out_dir = self.root / "eval-pi" / f"{branch.branch_id}-{pairs}"
            write_pair_records(out_dir, [4] * (wins * scale) + [0] * ((100 - wins) * scale), seed=seed)
            return zero_eval.inspect_fixed_eval(out_dir)

        coord3 = runner.TrainingBranchCoordinator(
            run_name="loop-pi",
            alphazero_root=self.az,
            commit=COMMIT,
            kind=training_kind,
            run_ledger=run_ledger3,
            shared_ledger=shared,
            run_vast_budget_usd=60.0,
            external_rl3_spent_usd=0.0,
            offers_fn=lambda: [offer],
            session_fn=lambda: [],
            rent_fn=lambda _b: runner.VastBranchRunResult(
                completed_cycles=1,
                all_cycles_complete=False,
                final_network_path=None,
                actual_cost_usd=None,
                destroyed=False,
                held_reason="salvage failed",
            ),
            eval_fn=fake_eval3,
            can_rent=lambda: True,
        )
        coord3.run_all()
        self.assertEqual([call for call in eval_calls3 if call[1] == 400], [])
        self.assertTrue(run_ledger3.derive_state().pending_vast_intents)

    def test_start_and_run_training_materialize_missing_source_archive(self):
        import io
        import tarfile
        from contextlib import redirect_stderr
        from scripts.loop import loop
        from scripts.loop.test_loop_phase1 import RunnerIntegrationFakeCommandTests, _git

        helper = RunnerIntegrationFakeCommandTests()
        ws = self.root / "start-archive-ws"
        repo, _, data_loop, meta = helper._setup_fake_env(ws)
        for toml_file in (REPO_ROOT / "scripts/loop/kinds").glob("*.toml"):
            text = toml_file.read_text(encoding="utf-8")
            if toml_file.name == "training.toml":
                text = (
                    text.replace("branch_from = 100", "branch_from = 3")
                    .replace("cycles_per_branch = 10", "cycles_per_branch = 2")
                    .replace("replay_buffer_games = 24000", "replay_buffer_games = 300")
                )
                self.assertIn("replay_buffer_games = 300", text)
            (repo / "scripts/loop/kinds" / toml_file.name).write_text(text, encoding="utf-8")
        _git(repo, "add", "scripts/loop/kinds")
        _git(repo, "commit", "-m", "chore: add all loop kinds for start test")
        head = _git(repo, "rev-parse", "HEAD")

        zero_dir = repo / "tools/train/zero"
        ort_lib = zero_dir / ".runtime/onnxruntime-linux-x64-gpu_cuda13-1.31.1/lib/libonnxruntime.so"
        ort_lib.parent.mkdir(parents=True, exist_ok=True)
        ort_lib.write_bytes(b"fake-ort")
        site = zero_dir / ".venv/lib/python3.13/site-packages"
        for rel in ("tensorrt_libs", "nvidia/cu13/lib", "nvidia/cudnn/lib"):
            (site / rel).mkdir(parents=True, exist_ok=True)
        (zero_dir / "env.sh").write_text(
            "#!/usr/bin/env bash\n"
            'ZERO_DIR="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)"\n'
            'ORT_DIR="$ZERO_DIR/.runtime/onnxruntime-linux-x64-gpu_cuda13-1.31.1"\n'
            'ZERO_SITE_PACKAGES="$ZERO_DIR/.venv/lib/python3.13/site-packages"\n'
            'export ORT_DYLIB_PATH="$ORT_DIR/lib/libonnxruntime.so"\n'
            'export LD_LIBRARY_PATH="$ZERO_SITE_PACKAGES/tensorrt_libs:$ZERO_SITE_PACKAGES/nvidia/cu13/lib:$ZERO_SITE_PACKAGES/nvidia/cudnn/lib${LD_LIBRARY_PATH:+:$LD_LIBRARY_PATH}"\n',
            encoding="utf-8",
        )

        archive_path = self.az / "src" / f"minase-{head}.tar"
        self.assertFalse(archive_path.exists())

        offer = make_offer(dph_total=0.5, storage_cost=0.1, inet_down_cost=0.001, inet_up_cost=0.001)
        old_path = os.environ["PATH"]
        os.environ["PATH"] = meta["bin_dir"] + os.pathsep + old_path
        try:
            # CLI rejects symlinked --alphazero-root instead of dereferencing it before validation
            az_link = ws / "az-link"
            az_link.symlink_to(self.az)
            with (
                mock.patch("scripts.vast.zero.rental.list_offers", return_value=[offer]),
                redirect_stderr(io.StringIO()),
            ):
                rc_sym = loop.main(
                    [
                        "start",
                        "--name",
                        "r-src-sym",
                        "--deadline",
                        "2099-01-01T00:00:00+00:00",
                        "--workstation-budget-hours",
                        "40",
                        "--kind-limit",
                        "training=20",
                        "--bench-cpu",
                        "2",
                        "--colab-budget-cu",
                        "0",
                        "--vast-budget-usd",
                        "60",
                        "--external-rl3-spent-usd",
                        "0",
                        "--session-budget-usd",
                        "10",
                        "--notify-cmd",
                        "/bin/true",
                        "--alphazero-root",
                        str(az_link),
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
                )
            self.assertEqual(rc_sym, 1)
            self.assertFalse(archive_path.exists())

            with mock.patch("scripts.vast.zero.rental.list_offers", return_value=[offer]):
                rc = loop.main(
                    [
                        "start",
                        "--name",
                        "r-src-tar",
                        "--deadline",
                        "2099-01-01T00:00:00+00:00",
                        "--workstation-budget-hours",
                        "40",
                        "--kind-limit",
                        "training=20",
                        "--bench-cpu",
                        "2",
                        "--colab-budget-cu",
                        "0",
                        "--vast-budget-usd",
                        "60",
                        "--external-rl3-spent-usd",
                        "0",
                        "--session-budget-usd",
                        "10",
                        "--notify-cmd",
                        "/bin/true",
                        "--alphazero-root",
                        str(self.az),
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
                )
            self.assertEqual(rc, 0)
            tracked_path = "scripts/loop/kinds/training.toml"
            expected = _git(repo, "show", f"{head}:{tracked_path}") + "\n"

            def check_archive():
                self.assertTrue(archive_path.is_file())
                with tarfile.open(archive_path, "r") as tf:
                    archived = tf.extractfile(tracked_path)
                    self.assertIsNotNone(archived)
                    self.assertEqual(archived.read().decode(), expected)

            check_archive()

            # Starting with both training budgets at 0 skips archive materialization and rejects later training budget extension.
            archive_path.unlink()
            self.assertEqual(
                loop.main(
                    [
                        "start",
                        "--name",
                        "r-src-ext",
                        "--deadline",
                        "2099-01-01T00:00:00+00:00",
                        "--workstation-budget-hours",
                        "40",
                        "--kind-limit",
                        "training=20",
                        "--bench-cpu",
                        "2",
                        "--colab-budget-cu",
                        "0",
                        "--vast-budget-usd",
                        "0",
                        "--external-rl3-spent-usd",
                        "0",
                        "--session-budget-usd",
                        "10",
                        "--notify-cmd",
                        "/bin/true",
                        "--alphazero-root",
                        str(self.az),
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
            self.assertFalse(archive_path.exists())
            later_path = repo / "scripts/loop/kinds/training.toml"
            later_path.write_text(later_path.read_text() + "\n# changed after the run started\n")
            _git(repo, "commit", "-am", "chore: edit training definition")
            lr_ext = runner.LoopRunner.load(repo_root=repo, data_loop_dir=data_loop, name="r-src-ext")
            lr_ext.run_ledger.append({"event_type": "run_status", "status": "interrupted"})
            with self.assertRaises(ValueError):
                lr_ext.extend(add_vast_budget_usd=60.0)
        finally:
            os.environ["PATH"] = old_path

    def test_extend_requeues_unfinished_held_control_preserving_trained_control_and_screening_holds(self):
        offer = make_offer(dph_total=0.5, storage_cost=0.1, inet_down_cost=0.001, inet_up_cost=0.001)
        lr = self._build_started_training_loop_runner("ext-ctrl-ws", "extctrl")
        for early in ("strength", "speed", "cleanup"):
            lr.run_ledger.append({"event_type": "kind_completed", "kind": early, "decision": "empty"})

        c1_net = self.root / "control-1-final.onnx"
        c1_net.write_bytes(b"c1-onnx")
        c2_label = "minase-loop-extctrl-control-2"
        c4_dir = self.az / c2_label / "cycle-0004"
        for sub in ("selfplay", "train", "check"):
            (c4_dir / sub).mkdir(parents=True, exist_ok=True)
        (c4_dir / "selfplay/chunk-00000.mnsd").write_bytes(b"c4-mnsd" * 20)
        (c4_dir / "selfplay/chunk-00000.json").write_text('{"chunk": 0}\n', encoding="utf-8")
        (c4_dir / "selfplay/config.json").write_text('{"games": 50}\n', encoding="utf-8")
        (c4_dir / "selfplay/summary.json").write_text(
            json.dumps({"games": 50, "chunks": 1, "training_positions": 2500,
                        "target_positions": 2500, "training_files": ["chunk-00000.mnsd"]}) + "\n",
            encoding="utf-8",
        )
        settings = lr.kind_defs["training"].settings["control_settings"]
        c4_bytes = b"c4-onnx" * 20
        c4_sha = hashlib.sha256(c4_bytes).hexdigest()
        base_sha = hashlib.sha256((self.az / "cycles-loop-rl3-base-v4/cycle-0003/train/model.onnx").read_bytes()).hexdigest()
        (c4_dir / "train/model.onnx").write_bytes(c4_bytes)
        (c4_dir / "train/checkpoint.pt").write_bytes(b"c4-ckpt" * 30)
        (c4_dir / "train/summary.json").write_text(
            json.dumps({"cycle": 4, "network_sha256": c4_sha, "config": {"seed": 2_000_004}}) + "\n",
            encoding="utf-8",
        )
        (c4_dir / "check/pytorch.json").write_text('{"positions": 16}\n', encoding="utf-8")
        pub4 = self.az / "nets" / c2_label / "cycle-0004.onnx"
        pub4.parent.mkdir(parents=True, exist_ok=True)
        pub4.write_bytes(c4_bytes)
        (self.az / f"{c2_label}.jsonl").write_text(
            json.dumps({
                **settings, "cycle": 4, "cycles_dir": c2_label,
                "base_cycles_dir": "cycles-loop-rl3-base-v4", "branch_from": 3,
                "generation_commit": lr.config["start_commit"], "trainer_commit": lr.config["start_commit"],
                "generation_seed_offset": 5_000_000,
                "generation": {"seed": 4 * 10**9 + 5_000_000, "network_sha256": base_sha},
                "network_sha256": c4_sha, "machine": {"vast_instance": 10},
            }) + "\n",
            encoding="utf-8",
        )
        (self.az / f"{c2_label}-sessions.jsonl").write_text(json.dumps({"cycle": 4}) + "\n", encoding="utf-8")

        # Prior settled reservations for control-1 ($1.50) and control-2's interrupted first attempt ($0.80).
        for res_id, spent in (("extctrl:control-1", 1.50), ("extctrl:control-2", 0.80)):
            lr.shared_ledger.reserve_vast_budget(
                reservation_id=res_id, run_name="extctrl", amount_usd=5.0,
                run_budget_usd=60.0, external_rl3_spent_usd=0.0,
            )
            lr.shared_ledger.settle_vast_budget(reservation_id=res_id, actual_cost_usd=spent)
        lr.run_ledger.append({
            "event_type": "training_branch_registered", "branch_id": "control-1",
            "settings": settings, "generation_seed_offset": 4_000_000, "train_seed_base": 1_000_000,
            "verdict": "trained", "final_network_path": str(c1_net),
            "result": {"completed_cycles": 2, "all_cycles_complete": True, "final_network_path": str(c1_net),
                       "actual_cost_usd": 1.50, "destroyed": True, "held_reason": None},
        })
        lr.run_ledger.append({
            "event_type": "training_branch_registered", "branch_id": "control-2",
            "settings": settings, "generation_seed_offset": 5_000_000, "train_seed_base": 2_000_000,
            "verdict": "held", "final_network_path": None, "reason": "rsync timed out",
            "result": {"completed_cycles": 1, "all_cycles_complete": False, "final_network_path": None,
                       "actual_cost_usd": 0.80, "destroyed": True, "held_reason": "rsync timed out"},
            "rental": {"reservation_id": "extctrl:control-2", "backend": "vast"},
        })
        lr.run_ledger.append({
            "event_type": "training_branch_registered", "branch_id": "b0099",
            "settings": settings, "generation_seed_offset": 6_000_000, "train_seed_base": 3_000_000,
            "verdict": "held", "final_network_path": None, "reason": "candidate failed",
        })
        lr.run_ledger.append({"event_type": "run_status", "status": "needs_investigation", "reason": "rsync timed out"})

        with mock.patch("scripts.vast.zero.zero_vast.check_auth_and_list_instances", return_value=(True, [])):
            lr.extend(add_vast_budget_usd=0.0)

        after_ext = lr.status()
        self.assertEqual(after_ext["status"], "interrupted")
        self.assertAlmostEqual(after_ext["vast_spent_usd"], 2.30, places=12)
        self.assertEqual(after_ext["training_branches"]["control-1"]["verdict"], "trained")
        self.assertEqual(after_ext["training_branches"]["control-2"]["verdict"], "queued")
        self.assertIsNone(after_ext["training_branches"]["control-2"]["result"])
        self.assertEqual(after_ext["training_branches"]["b0099"]["verdict"], "held")

        # Now resume run(): control-1 must NOT be re-rented, control-2 must rent under extctrl:control-2:2 and screen.
        rented_calls = []
        c2_net = self.root / "control-2-final.onnx"
        c2_net.write_bytes(b"c2-onnx")

        def fake_rent(*, branch, **_kwargs):
            rented_calls.append((branch.branch_id, branch.rental["reservation_id"]))
            return {
                "completed_cycles": 2, "all_cycles_complete": True, "final_network_path": str(c2_net),
                "actual_cost_usd": 0.90, "destroyed": True, "held_reason": None,
            }

        minase_bin = lr.directory / "bin/minase"
        minase_bin.write_text(
            f"#!{sys.executable}\n"
            "import hashlib, json, pathlib, sys\n"
            "args = sys.argv[1:]\n"
            "if '--run-dir' in args:\n"
            "    run_dir = pathlib.Path(args[args.index('--run-dir') + 1])\n"
            "    seed = int(args[args.index('--seed') + 1])\n"
            "    pairs = int(args[args.index('--pairs') + 1])\n"
            "    (run_dir / 'pairs').mkdir(parents=True, exist_ok=True)\n"
            "    opts = [o.split('=', 1) for o in [args[i + 1] for i, a in enumerate(args) if a == '--candidate-option']]\n"
            "    nn_sha = hashlib.sha256(pathlib.Path(dict(opts)['NnModel']).read_bytes()).hexdigest()\n"
            "    (run_dir / 'manifest.json').write_text(json.dumps({"
            "'seed': seed, 'rules_source': 'lishogi', 'max_ply': 4096, 'mode': {'kind': 'elo', 'pairs': pairs}, "
            "'candidate': {'identity': {'kind': 'commit', 'hash': args[args.index('--candidate') + 1].removeprefix('commit:')}, "
            "'options': opts, 'limit': {'nodes': 800}, 'network_sha256': nn_sha}, "
            "'baseline': {'identity': {'kind': 'commit', 'hash': args[args.index('--baseline') + 1].removeprefix('commit:')}, "
            "'limit': {'nodes': 500}}}))\n"
            "    (run_dir / 'invocations.json').write_text(json.dumps([{'target_pairs': pairs}]))\n"
            "    (run_dir / 'summary.json').write_text(json.dumps({'active_wall_time_ns': 1000, 'interrupted': False, 'invocation_active': False}))\n"
            "    term = {'kind': 'adjudicated_win', 'winner': 'black', 'reason': 'royal_capture'}\n"
            "    for i in range(1, pairs + 1):\n"
            "        cat = 4 if i <= 25 else 0\n"
            "        (run_dir / 'pairs' / f'{i:020d}.json').write_text(json.dumps("
            "{'pair_number': i, 'category': cat, 'opening': {'seed': seed + i, 'moves': []}, 'games': [{'termination': term}, {'termination': term}]}))\n",
            encoding="utf-8",
        )
        minase_bin.chmod(0o755)
        lr.config["minase_sha256"] = hashlib.sha256(minase_bin.read_bytes()).hexdigest()
        (lr.directory / "config.json").write_text(json.dumps(lr.config) + "\n", encoding="utf-8")

        fake_bin = self.root / "ext-ctrl-bin"
        fake_bin.mkdir()
        (fake_bin / "compute").write_text("#!/bin/sh\nexec \"$@\"\n", encoding="utf-8")
        (fake_bin / "compute").chmod(0o755)
        exhausted_omp = session.SessionResult(
            output=session.TrainingSessionOutput(outcome="exhausted", branches=(), reason=None, out_of_scope_ideas=None),
            cost_usd=0.05, failure=None, cost_verified=True,
        )
        with (
            self._no_external_measurement(fake_bin),
            mock.patch("scripts.vast.zero.zero_vast.check_auth_and_list_instances", return_value=(True, [])),
            mock.patch("scripts.vast.zero.rental.list_offers", return_value=[offer]),
            mock.patch("scripts.vast.zero.rental.run_branch", side_effect=fake_rent),
            mock.patch("scripts.loop.session.run_omp_session", return_value=exhausted_omp),
        ):
            lr.run()

        self.assertEqual(rented_calls, [("control-2", "extctrl:control-2:2")])
        done = lr.status()
        self.assertEqual(done["status"], "completed")
        self.assertEqual(done["training_branches"]["control-1"]["verdict"], "screened")
        self.assertEqual(done["training_branches"]["control-2"]["verdict"], "screened")
        self.assertAlmostEqual(done["vast_spent_usd"], 3.20, places=12)

        # A control branch held during screening (screening is not None) must NOT be re-queued by extend().
        lr_scr = self._build_started_training_loop_runner("ext-scr-ws", "extscr")
        lr_scr.run_ledger.append({
            "event_type": "training_branch_registered", "branch_id": "control-1",
            "settings": settings, "generation_seed_offset": 4_000_000, "train_seed_base": 1_000_000,
            "verdict": "held", "final_network_path": str(c1_net),
            "screening": {"summary": {"score_rate": 0.02, "held": True, "hold_reason": "score rate below 0.10"}},
            "reason": "score rate below 0.10",
        })
        lr_scr.run_ledger.append({"event_type": "run_status", "status": "needs_investigation", "reason": "score rate below 0.10"})
        with mock.patch("scripts.vast.zero.zero_vast.check_auth_and_list_instances", return_value=(True, [])):
            lr_scr.extend(add_vast_budget_usd=0.0)
        self.assertEqual(lr_scr.status()["training_branches"]["control-1"]["verdict"], "held")

    def test_extend_recovers_post_training_401_re_enables_vast_and_screens_without_rerenting(self):
        offer = make_offer(dph_total=0.25, storage_cost=0.20, inet_down_cost=0.003, inet_up_cost=0.004)
        lr = self._build_started_training_loop_runner("ext-401-ws", "ext401")
        for early in ("strength", "speed", "cleanup"):
            lr.run_ledger.append({"event_type": "kind_completed", "kind": early})
        settings = lr.kind_defs["training"].settings["control_settings"]
        base_sha = hashlib.sha256((self.az / "cycles-loop-rl3-base-v4/cycle-0003/train/model.onnx").read_bytes()).hexdigest()

        c1_net = self.root / "ext401-c1.onnx"
        c1_net.write_bytes(b"c1-onnx")
        c2_label = "minase-loop-ext401-control-2"
        prev_sha = base_sha
        for cyc in (4, 5):
            cdir = self.az / c2_label / f"cycle-{cyc:04d}"
            for sub in ("selfplay", "train", "check"):
                (cdir / sub).mkdir(parents=True, exist_ok=True)
            (cdir / "selfplay/chunk-00000.mnsd").write_bytes(f"c{cyc}-mnsd".encode() * 20)
            (cdir / "selfplay/summary.json").write_text(
                json.dumps({"games": 50, "chunks": 1, "training_positions": 2500,
                            "target_positions": 2500, "training_files": ["chunk-00000.mnsd"]}) + "\n",
                encoding="utf-8",
            )
            net_bytes = f"c{cyc}-onnx".encode() * 20
            net_sha = hashlib.sha256(net_bytes).hexdigest()
            (cdir / "train/model.onnx").write_bytes(net_bytes)
            (cdir / "train/checkpoint.pt").write_bytes(b"ckpt" * 20)
            (cdir / "train/summary.json").write_text(
                json.dumps({"cycle": cyc, "network_sha256": net_sha, "config": {"seed": 2_000_000 + cyc}}) + "\n",
                encoding="utf-8",
            )
            (cdir / "check/pytorch.json").write_text('{"positions": 16}\n', encoding="utf-8")
            pub = self.az / "nets" / c2_label / f"cycle-{cyc:04d}.onnx"
            pub.parent.mkdir(parents=True, exist_ok=True)
            pub.write_bytes(net_bytes)
            with (self.az / f"{c2_label}.jsonl").open("a", encoding="utf-8") as f:
                f.write(json.dumps({
                    **settings, "cycle": cyc, "cycles_dir": c2_label,
                    "base_cycles_dir": "cycles-loop-rl3-base-v4", "branch_from": 3,
                    "generation_commit": lr.config["start_commit"], "trainer_commit": lr.config["start_commit"],
                    "generation_seed_offset": 5_000_000,
                    "generation": {"seed": cyc * 10**9 + 5_000_000, "network_sha256": prev_sha},
                    "network_sha256": net_sha, "machine": {"vast_instance": 888},
                }) + "\n")
            with (self.az / f"{c2_label}-sessions.jsonl").open("a", encoding="utf-8") as f:
                f.write(json.dumps({"cycle": cyc}) + "\n")
            prev_sha = net_sha

        c2_final = self.az / c2_label / "cycle-0005/train/model.onnx"
        c2_dir = lr.directory / "training/control-2"
        c2_dir.mkdir(parents=True, exist_ok=True)
        from scripts.vast.zero import rental as vast_rental
        vast_rental.TransferJournal(
            c2_dir / "transfers.json",
            zero_vast.TransferTracker(upload_bytes_cap=10_000_000, download_bytes_cap=10_000_000, uploaded=1000, downloaded=500),
        ).save()

        lr.shared_ledger.reserve_vast_budget(
            reservation_id="ext401:control-2:2", run_name="ext401", amount_usd=7.0,
            run_budget_usd=60.0, external_rl3_spent_usd=0.0,
        )
        lr.run_ledger.append({
            "event_type": "training_branch_registered", "branch_id": "control-1",
            "settings": settings, "generation_seed_offset": 4_000_000, "train_seed_base": 1_000_000,
            "verdict": "trained", "final_network_path": str(c1_net),
        })
        lr.run_ledger.append({
            "event_type": "training_branch_registered", "branch_id": "control-2",
            "settings": settings, "generation_seed_offset": 5_000_000, "train_seed_base": 2_000_000,
        })
        rental_info = {
            "label": c2_label, "offer": offer, "instance_id": 888, "phase": "salvaged",
            "jobs_started": True, "started": 1400.0, "last_alive_at": 4600.0, "self_stop": 20000,
            "reservation_id": "ext401:control-2:2", "backend": "vast", "gpu": "RTX 5070 Ti",
            "transfer": {"upload_bytes_cap": 10_000_000, "download_bytes_cap": 10_000_000},
            "quote": {"transfer_cap_usd": 0.05, "total_usd": 7.0},
        }
        lr.run_ledger.append({
            "event_type": "intent_vast_create", "reservation_id": "ext401:control-2:2",
            "branch_id": "control-2", "label": c2_label, "amount_usd": 7.0,
        })
        lr.run_ledger.append({
            "event_type": "training_branch_updated", "branch_id": "control-2",
            "verdict": "held", "rental": rental_info, "final_network_path": str(c2_final),
            "result": {"completed_cycles": 2, "all_cycles_complete": True, "final_network_path": str(c2_final),
                       "actual_cost_usd": None, "destroyed": False, "held_reason": "401 expired"},
            "reason": "401 expired",
        })
        lr.run_ledger.append({"event_type": "vast_rental_disabled", "reason": "Vast deletion or cost unconfirmed"})
        lr.run_ledger.append({"event_type": "run_status", "status": "needs_investigation", "reason": "401 expired"})

        stopped_inst = [{"id": 888, "label": c2_label, "actual_status": "exited", "intended_status": "stopped"}]
        # While destroy still fails with 401, extend() must keep vast_disabled_reason, held verdict, and open reservation!
        with (
            mock.patch("scripts.vast.zero.zero_vast.check_auth_and_list_instances", return_value=(True, stopped_inst)),
            mock.patch("scripts.vast.common.common.destroy", side_effect=RuntimeError("HTTP 401")),
        ):
            lr.extend(add_vast_budget_usd=0.0)
        self.assertIsNotNone(lr.status()["vast_disabled_reason"])
        self.assertEqual(lr.status()["training_branches"]["control-2"]["verdict"], "held")
        self.assertEqual(lr.status()["vast_reserved_usd"], 7.0)

        # Once 2FA is refreshed, extend() destroys 888, settles reservation, preserves rental/completion metadata,
        # clears vast_disabled_reason, and requeues control-2!
        destroyed = []
        with (
            mock.patch("scripts.vast.zero.zero_vast.check_auth_and_list_instances", return_value=(True, stopped_inst)),
            mock.patch("scripts.vast.common.common.destroy", side_effect=destroyed.append),
            mock.patch("time.time", return_value=5000.0),
        ):
            lr.extend(add_vast_budget_usd=0.0)

        self.assertEqual(destroyed, [888])
        journal_cost = vast_rental.TransferJournal.load(c2_dir / "transfers.json").cost(offer)
        expected_cost = zero_vast.compute_actual_vast_cost(
            offer, started=1400.0, stopped_at=5000.0, destroyed_at=5000.0,
            disk_gb=lr.kind_defs["training"].settings["disk_gb"], transfer_cost_usd=journal_cost,
        )
        ext_st = lr.status()
        self.assertEqual(ext_st["status"], "interrupted")
        self.assertIsNone(ext_st["vast_disabled_reason"])
        self.assertEqual(ext_st["vast_reserved_usd"], 0)
        self.assertAlmostEqual(ext_st["vast_spent_usd"], expected_cost, places=9)
        self.assertEqual(ext_st["training_branches"]["control-2"]["verdict"], "queued")
        derived_after_ext = lr.run_ledger.derive_state().training_branches["control-2"]
        self.assertEqual(derived_after_ext.final_network_path, str(c2_final))
        self.assertEqual(derived_after_ext.rental.get("backend"), "vast")
        self.assertEqual(derived_after_ext.rental.get("gpu"), "RTX 5070 Ti")
        self.assertEqual(derived_after_ext.rental.get("phase"), "destroyed")
        self.assertEqual(derived_after_ext.rental.get("stopped_at"), 5000.0)
        self.assertAlmostEqual(derived_after_ext.rental.get("actual_cost_usd"), expected_cost, places=9)

        # An orphaned unsettled reservation in shared_ledger must fail fast in extend() without modifying config.json!
        lr.shared_ledger.reserve_vast_budget(
            reservation_id="ext401:orphan", run_name="ext401", amount_usd=1.0,
            run_budget_usd=60.0, external_rl3_spent_usd=0.0,
        )
        before_cfg = (lr.directory / "config.json").read_text(encoding="utf-8")
        with (
            mock.patch("scripts.vast.zero.zero_vast.check_auth_and_list_instances", return_value=(True, [])),
            self.assertRaises(ledger.LedgerError),
        ):
            lr.extend(add_workstation_budget_hours=2.0)
        self.assertEqual((lr.directory / "config.json").read_text(encoding="utf-8"), before_cfg)
        lr.shared_ledger.settle_vast_budget(reservation_id="ext401:orphan", actual_cost_usd=0.0, run_name="ext401")

        # Prepare pinned minase and compute wrapper.
        minase_bin = lr.directory / "bin/minase"
        minase_bin.write_text(
            f"#!{sys.executable}\n"
            "import hashlib, json, pathlib, sys\n"
            "args = sys.argv[1:]\n"
            "if '--run-dir' in args:\n"
            "    run_dir = pathlib.Path(args[args.index('--run-dir') + 1])\n"
            "    seed = int(args[args.index('--seed') + 1])\n"
            "    pairs = int(args[args.index('--pairs') + 1])\n"
            "    (run_dir / 'pairs').mkdir(parents=True, exist_ok=True)\n"
            "    opts = [o.split('=', 1) for o in [args[i + 1] for i, a in enumerate(args) if a == '--candidate-option']]\n"
            "    nn_sha = hashlib.sha256(pathlib.Path(dict(opts)['NnModel']).read_bytes()).hexdigest()\n"
            "    (run_dir / 'manifest.json').write_text(json.dumps({"
            "'seed': seed, 'rules_source': 'lishogi', 'max_ply': 4096, 'mode': {'kind': 'elo', 'pairs': pairs}, "
            "'candidate': {'identity': {'kind': 'commit', 'hash': args[args.index('--candidate') + 1].removeprefix('commit:')}, "
            "'options': opts, 'limit': {'nodes': 800}, 'network_sha256': nn_sha}, "
            "'baseline': {'identity': {'kind': 'commit', 'hash': args[args.index('--baseline') + 1].removeprefix('commit:')}, "
            "'limit': {'nodes': 500}}}))\n"
            "    (run_dir / 'invocations.json').write_text(json.dumps([{'target_pairs': pairs}]))\n"
            "    (run_dir / 'summary.json').write_text(json.dumps({'active_wall_time_ns': 1000, 'interrupted': False, 'invocation_active': False}))\n"
            "    term = {'kind': 'adjudicated_win', 'winner': 'black', 'reason': 'royal_capture'}\n"
            "    for i in range(1, pairs + 1):\n"
            "        cat = 4 if i <= 25 else 0\n"
            "        (run_dir / 'pairs' / f'{i:020d}.json').write_text(json.dumps("
            "{'pair_number': i, 'category': cat, 'opening': {'seed': seed + i, 'moves': []}, 'games': [{'termination': term}, {'termination': term}]}))\n",
            encoding="utf-8",
        )
        minase_bin.chmod(0o755)
        lr.config["minase_sha256"] = hashlib.sha256(minase_bin.read_bytes()).hexdigest()
        (lr.directory / "config.json").write_text(json.dumps(lr.config) + "\n", encoding="utf-8")
        fake_bin = self.root / "ext-401-bin"
        fake_bin.mkdir()
        (fake_bin / "compute").write_text("#!/bin/sh\nexec \"$@\"\n", encoding="utf-8")
        (fake_bin / "compute").chmod(0o755)

        # If NAS cycles are rolled back to a clean 1-cycle prefix while final_network_path is already recorded,
        # run() must fail fast without querying offers or renting!
        cycles_ledger_path = self.az / f"{c2_label}.jsonl"
        full_cycles_ledger = cycles_ledger_path.read_text(encoding="utf-8")
        sessions_path = self.az / f"{c2_label}-sessions.jsonl"
        full_sessions = sessions_path.read_text(encoding="utf-8")
        cycles_ledger_path.write_text(full_cycles_ledger.splitlines()[0] + "\n", encoding="utf-8")
        sessions_path.write_text(json.dumps({"cycle": 4}) + "\n", encoding="utf-8")
        with (
            self._no_external_measurement(fake_bin),
            mock.patch("scripts.vast.zero.zero_vast.check_auth_and_list_instances", return_value=(True, [])),
            mock.patch("scripts.vast.zero.rental.list_offers", side_effect=AssertionError("must not query offers")) as offers_mock,
            mock.patch("scripts.vast.zero.rental.run_branch", side_effect=AssertionError("must not rent")) as rent_mock,
            self.assertRaisesRegex(ValueError, "disagrees with completed NAS cycles"),
        ):
            lr.run()
        offers_mock.assert_not_called()
        rent_mock.assert_not_called()
        self.assertEqual(lr.status()["status"], "needs_investigation")

        # Restore NAS ledgers; if recorded final_network_path disagrees with the canonical final cycle path,
        # run() must also fail fast without screening the wrong path!
        cycles_ledger_path.write_text(full_cycles_ledger, encoding="utf-8")
        sessions_path.write_text(full_sessions, encoding="utf-8")
        with mock.patch("scripts.vast.zero.zero_vast.check_auth_and_list_instances", return_value=(True, [])):
            lr.extend(add_vast_budget_usd=0.0)
        lr.run_ledger.append({
            "event_type": "training_branch_updated", "branch_id": "control-2",
            "final_network_path": str(self.az / c2_label / "cycle-0004/train/model.onnx"),
        })
        with (
            self._no_external_measurement(fake_bin),
            mock.patch("scripts.vast.zero.zero_vast.check_auth_and_list_instances", return_value=(True, [])),
            self.assertRaisesRegex(ValueError, "recorded final network path mismatch"),
        ):
            lr.run()
        self.assertEqual(lr.status()["status"], "needs_investigation")

        # Restore canonical final_network_path, extend() back to interrupted, and confirm run() screens both controls
        # without renting and preserves provider, GPU, and duration in retrospective.md!
        lr.run_ledger.append({
            "event_type": "training_branch_updated", "branch_id": "control-2",
            "final_network_path": str(c2_final),
        })
        with mock.patch("scripts.vast.zero.zero_vast.check_auth_and_list_instances", return_value=(True, [])):
            lr.extend(add_vast_budget_usd=0.0)
        exhausted_omp = session.SessionResult(
            output=session.TrainingSessionOutput(outcome="exhausted", branches=(), reason=None, out_of_scope_ideas=None),
            cost_usd=0.05, failure=None, cost_verified=True,
        )
        with (
            self._no_external_measurement(fake_bin),
            mock.patch("scripts.vast.zero.zero_vast.check_auth_and_list_instances", return_value=(True, [])),
            mock.patch("scripts.vast.zero.rental.list_offers", side_effect=AssertionError("must not query offers")) as offers_mock,
            mock.patch("scripts.vast.zero.rental.run_branch", side_effect=AssertionError("must not rent")) as rent_mock,
            mock.patch("scripts.loop.session.run_omp_session", return_value=exhausted_omp),
        ):
            lr.run()
        offers_mock.assert_not_called()
        rent_mock.assert_not_called()
        done = lr.status()
        self.assertEqual(done["status"], "completed")
        self.assertEqual(done["training_branches"]["control-1"]["verdict"], "screened")
        self.assertEqual(done["training_branches"]["control-2"]["verdict"], "screened")
        retro_text = (lr.directory / "retrospective.md").read_text(encoding="utf-8")
        self.assertIn("| control-2 |", retro_text)
        self.assertIn("| vast | RTX 5070 Ti | screened |", retro_text)
        self.assertIn("| estimated_branch_hours | training | 10 | 1 |", retro_text)

    def _register_screened_controls_with_raw_blobs(self, lr, run_name):
        training_kind = lr.kind_defs["training"]
        raw_pairs = [{"pair_number": i, "opening": {"seed": i, "moves": ["7g7f"]}, "score": 0.5} for i in range(1, 11)]
        for bid, score_rate in (("control-1", 0.15), ("control-2", 0.20)):
            model_path = self.az / f"minase-loop-{run_name}-{bid}" / "cycle-0005" / "train" / "model.onnx"
            model_path.parent.mkdir(parents=True, exist_ok=True)
            model_path.write_bytes(b"fake-onnx")
            lr.run_ledger.append({
                "event_type": "training_branch_registered",
                "branch_id": bid,
                "settings": training_kind.settings["control_settings"],
                "generation_seed_offset": 10_000_000 if bid == "control-1" else 20_000_000,
                "train_seed_base": 1_000_000 if bid == "control-1" else 2_000_000,
                "verdict": "screened",
                "final_network_path": str(model_path),
                "rental": {
                    "backend": "vast",
                    "gpu": "RTX 5080",
                    "phase": "destroyed",
                    "actual_cost_usd": 1.8,
                    "offer": {"id": 42, "dph_total": 0.25, "raw_offer_sentinel": "MUST_NOT_APPEAR"},
                },
                "screening": {
                    "summary": {
                        "pairs": raw_pairs,
                        "attempted_pairs": 100,
                        "valid_pairs": 100,
                        "discarded_pairs": 0,
                        "engine_failures": 0,
                        "score_rate": score_rate,
                        "held": False,
                        "hold_reason": None,
                    },
                    "comparison": {"valid_both": {"pair_count": 100, "mean": 0.05, "lower": 0.0, "upper": 0.1}},
                },
            })

    def test_training_session_prompt_summarizes_branches_without_raw_pairs_or_offer(self):
        lr = self._build_started_training_loop_runner("prompt-sum-ws", "run-prompt-sum")
        for early in ("strength", "speed", "cleanup"):
            lr.run_ledger.append({"event_type": "kind_completed", "kind": early})
        self._register_screened_controls_with_raw_blobs(lr, "run-prompt-sum")

        observed_prompts = []

        def capture_omp(*, prompt, **_kwargs):
            observed_prompts.append(prompt)
            return session.SessionResult(
                output=session.TrainingSessionOutput(outcome="exhausted", branches=(), reason="done", out_of_scope_ideas=None),
                cost_usd=0.05, failure=None, cost_verified=True,
            )

        fake_bin = self.root / "prompt-sum-bin"
        fake_bin.mkdir()
        (fake_bin / "compute").write_text("#!/bin/sh\nexec \"$@\"\n", encoding="utf-8")
        (fake_bin / "compute").chmod(0o755)
        with (
            self._no_external_measurement(fake_bin),
            mock.patch("scripts.vast.zero.zero_vast.check_auth_and_list_instances", return_value=(True, [])),
            mock.patch("scripts.vast.zero.rental.list_offers", return_value=[]),
            mock.patch("scripts.loop.session.run_omp_session", side_effect=capture_omp),
        ):
            lr.run()

        self.assertEqual(len(observed_prompts), 1)
        prompt_text = observed_prompts[0]
        self.assertIn("RTX 5080", prompt_text)
        self.assertIn("0.15", prompt_text)
        self.assertNotIn("MUST_NOT_APPEAR", prompt_text)
        self.assertNotIn('"opening"', prompt_text)
        final_state = lr.run_ledger.derive_state()
        self.assertEqual(len(final_state.training_branches["control-1"].screening["summary"]["pairs"]), 10)
        self.assertEqual(final_state.training_branches["control-1"].rental["offer"]["raw_offer_sentinel"], "MUST_NOT_APPEAR")

    def test_extend_reenables_disabled_training_even_after_control_ranking_and_respects_exclusions(self):
        lr = self._build_started_training_loop_runner("ext-reenable-ws", "run-ext-reenable")
        # Real kinds only: strength has zero limit, speed is exhausted (positive limit), cleanup is completed (positive limit).
        lr.config["kind_limits"] = {"strength": 0.0, "speed": 4.0, "cleanup": 4.0, "training": 24.0}
        (lr.directory / "config.json").write_text(json.dumps(lr.config) + "\n", encoding="utf-8")
        self._register_screened_controls_with_raw_blobs(lr, "run-ext-reenable")
        # Control-1 having completed ranking must NOT block re-enabling training because no candidate has ranked yet.
        lr.run_ledger.append({
            "event_type": "training_branch_updated",
            "branch_id": "control-1",
            "ranking": {"summary": {"pairs": [], "attempted_pairs": 400, "valid_pairs": 400,
                                    "discarded_pairs": 0, "engine_failures": 0, "score_rate": 0.16,
                                    "held": False, "hold_reason": None}},
        })
        lr.run_ledger.append({"event_type": "kind_completed", "kind": "cleanup", "decision": "done"})
        for kind_name in ("training", "strength", "speed", "cleanup"):
            lr.run_ledger.append({"event_type": "session_finished", "kind": kind_name, "outcome": "failed"})
            lr.run_ledger.append({"event_type": "session_finished", "kind": kind_name, "outcome": "failed"})
        lr.run_ledger.append({"event_type": "session_finished", "kind": "speed", "outcome": "exhausted"})
        lr.run_ledger.append({"event_type": "run_status", "status": "interrupted"})

        # Failed Vast recovery during extend() must NOT re-enable disabled kinds.
        with mock.patch("scripts.vast.zero.zero_vast.check_auth_and_list_instances", return_value=(False, [])):
            lr.extend(add_vast_budget_usd=0.0)
        self.assertIn("training", lr.run_ledger.derive_state().disabled_kinds)

        # Successful extend() re-enables only training, keeping zero-limit, exhausted, and completed kinds disabled.
        with mock.patch("scripts.vast.zero.zero_vast.check_auth_and_list_instances", return_value=(True, [])):
            lr.extend(add_vast_budget_usd=0.0)
        after_extend = lr.run_ledger.derive_state()
        self.assertNotIn("training", after_extend.disabled_kinds)
        self.assertEqual(after_extend.disabled_kinds, {"strength", "speed", "cleanup"})

    def test_extend_does_not_reenable_training_after_candidate_ranking_started(self):
        lr = self._build_started_training_loop_runner("ext-ranked-ws", "run-ext-ranked")
        self._register_screened_controls_with_raw_blobs(lr, "run-ext-ranked")
        lr.run_ledger.append({
            "event_type": "training_branch_registered",
            "branch_id": "b0001",
            "settings": lr.kind_defs["training"].settings["control_settings"],
            "generation_seed_offset": 30_000_000,
            "train_seed_base": 3_000_000,
            "verdict": "ranked",
            "final_network_path": str(self.az / "b0001.onnx"),
            "ranking": {"summary": {"pairs": [], "attempted_pairs": 400, "valid_pairs": 400,
                                    "discarded_pairs": 0, "engine_failures": 0, "score_rate": 0.50,
                                    "held": False, "hold_reason": None}},
        })
        lr.run_ledger.append({"event_type": "session_finished", "kind": "training", "outcome": "failed"})
        lr.run_ledger.append({"event_type": "session_finished", "kind": "training", "outcome": "failed"})
        lr.run_ledger.append({"event_type": "run_status", "status": "interrupted"})

        with mock.patch("scripts.vast.zero.zero_vast.check_auth_and_list_instances", return_value=(True, [])):
            lr.extend(add_vast_budget_usd=0.0)
        self.assertIn("training", lr.run_ledger.derive_state().disabled_kinds)

    def test_extend_requeues_completed_held_candidate_for_screening_without_rerenting_and_keeps_incomplete_held(self):
        offer = make_offer(dph_total=0.25, storage_cost=0.20, inet_down_cost=0.003, inet_up_cost=0.004)
        lr = self._build_started_training_loop_runner("ext-cand-ws", "extcand")
        for early in ("strength", "speed", "cleanup"):
            lr.run_ledger.append({"event_type": "kind_completed", "kind": early})
        eval_seed = lr.shared_ledger.allocate_seed("extcand", "training-evaluation")
        settings = lr.kind_defs["training"].settings["control_settings"]
        base_dir = lr.kind_defs["training"].settings["base_cycles_dir"]
        base_sha = hashlib.sha256((self.az / f"{base_dir}/cycle-0003/train/model.onnx").read_bytes()).hexdigest()
        for bid, wins in (("control-1", 15), ("control-2", 18)):
            c_path = self.az / f"minase-loop-extcand-{bid}" / "cycle-0005" / "train" / "model.onnx"
            c_path.parent.mkdir(parents=True, exist_ok=True)
            c_path.write_bytes(b"fake-onnx")
            ctrl_pairs = [
                {"pair_number": i, "opening": {"seed": eval_seed + i, "moves": []}, "score": 1.0 if i <= wins else 0.0}
                for i in range(1, 101)
            ]
            lr.run_ledger.append({
                "event_type": "training_branch_registered",
                "branch_id": bid,
                "settings": settings,
                "generation_seed_offset": 10_000_000 if bid == "control-1" else 20_000_000,
                "train_seed_base": 1_000_000 if bid == "control-1" else 2_000_000,
                "verdict": "screened",
                "final_network_path": str(c_path),
                "screening": {
                    "summary": {
                        "pairs": ctrl_pairs, "attempted_pairs": 100, "valid_pairs": 100,
                        "discarded_pairs": 0, "engine_failures": 0, "score_rate": wins / 100.0,
                        "held": False, "hold_reason": None,
                    },
                },
            })

        # Register an incomplete held candidate (b0007) that must stay held after extend().
        lr.shared_ledger.reserve_vast_budget(
            reservation_id="extcand:b0007", run_name="extcand", amount_usd=7.0,
            run_budget_usd=60.0, external_rl3_spent_usd=0.0,
        )
        lr.shared_ledger.settle_vast_budget(reservation_id="extcand:b0007", actual_cost_usd=0.81)
        lr.run_ledger.append({
            "event_type": "training_branch_registered",
            "branch_id": "b0007",
            "settings": settings,
            "generation_seed_offset": 30_000_000,
            "train_seed_base": 3_000_000,
            "verdict": "held",
            "final_network_path": None,
            "result": {"completed_cycles": 0, "all_cycles_complete": False, "final_network_path": None,
                       "actual_cost_usd": 0.81, "destroyed": True, "held_reason": "nas staging error"},
            "reason": "nas staging error",
        })

        # Populate all completed NAS cycles (4 and 5) for candidate b0008, then hold it on post-training salvage failure.
        b8_label = "minase-loop-extcand-b0008"
        prev_sha = base_sha
        for cyc in (4, 5):
            cdir = self.az / b8_label / f"cycle-{cyc:04d}"
            for sub in ("selfplay", "train", "check"):
                (cdir / sub).mkdir(parents=True, exist_ok=True)
            (cdir / "selfplay/chunk-00000.mnsd").write_bytes(f"b8c{cyc}-mnsd".encode() * 20)
            (cdir / "selfplay/summary.json").write_text(
                json.dumps({"games": 50, "chunks": 1, "training_positions": 2500,
                            "target_positions": 2500, "training_files": ["chunk-00000.mnsd"]}) + "\n",
                encoding="utf-8",
            )
            net_bytes = f"b8c{cyc}-onnx".encode() * 20
            net_sha = hashlib.sha256(net_bytes).hexdigest()
            (cdir / "train/model.onnx").write_bytes(net_bytes)
            (cdir / "train/checkpoint.pt").write_bytes(b"ckpt" * 20)
            (cdir / "train/summary.json").write_text(
                json.dumps({"cycle": cyc, "network_sha256": net_sha, "config": {"seed": 4_000_000 + cyc}}) + "\n",
                encoding="utf-8",
            )
            (cdir / "check/pytorch.json").write_text('{"positions": 16}\n', encoding="utf-8")
            pub = self.az / "nets" / b8_label / f"cycle-{cyc:04d}.onnx"
            pub.parent.mkdir(parents=True, exist_ok=True)
            pub.write_bytes(net_bytes)
            with (self.az / f"{b8_label}.jsonl").open("a", encoding="utf-8") as f:
                f.write(json.dumps({
                    **settings, "cycle": cyc, "cycles_dir": b8_label,
                    "base_cycles_dir": base_dir, "branch_from": 3,
                    "generation_commit": lr.config["start_commit"], "trainer_commit": lr.config["start_commit"],
                    "generation_seed_offset": 40_000_000,
                    "generation": {"seed": cyc * 10**9 + 40_000_000, "network_sha256": prev_sha},
                    "network_sha256": net_sha, "machine": {"vast_instance": 889},
                }) + "\n")
            with (self.az / f"{b8_label}-sessions.jsonl").open("a", encoding="utf-8") as f:
                f.write(json.dumps({"cycle": cyc}) + "\n")
            prev_sha = net_sha

        b8_final = self.az / b8_label / "cycle-0005/train/model.onnx"
        b8_dir = lr.directory / "training/b0008"
        b8_dir.mkdir(parents=True, exist_ok=True)
        from scripts.vast.zero import rental as vast_rental
        vast_rental.TransferJournal(
            b8_dir / "transfers.json",
            zero_vast.TransferTracker(upload_bytes_cap=10_000_000, download_bytes_cap=10_000_000,
                                      uploaded=1_000_000, downloaded=2_000_000),
        ).save()
        lr.shared_ledger.reserve_vast_budget(
            reservation_id="extcand:b0008", run_name="extcand", amount_usd=7.0,
            run_budget_usd=60.0, external_rl3_spent_usd=0.0,
        )
        lr.run_ledger.append({
            "event_type": "training_branch_registered",
            "branch_id": "b0008",
            "settings": settings,
            "generation_seed_offset": 40_000_000,
            "train_seed_base": 4_000_000,
            "verdict": "held",
            "final_network_path": str(b8_final),
            "rental": {
                "label": b8_label, "offer": offer, "instance_id": 889,
                "phase": "network_checked", "jobs_started": True,
                "started": 1400.0, "stopped_at": 4800.0, "self_stop": 7200.0,
                "reservation_id": "extcand:b0008", "backend": "vast", "gpu": "RTX 5080",
                "transfer": {"upload_bytes_cap": 10_000_000, "download_bytes_cap": 10_000_000},
                "quote": {"transfer_cap_usd": 0.05, "total_usd": 7.0},
            },
            "result": {"completed_cycles": 2, "all_cycles_complete": True, "final_network_path": str(b8_final),
                       "actual_cost_usd": None, "destroyed": False, "held_reason": "salvage ssh 255"},
            "reason": "salvage ssh 255",
        })
        lr.run_ledger.append({
            "event_type": "intent_vast_create", "reservation_id": "extcand:b0008",
            "branch_id": "b0008", "label": b8_label, "amount_usd": 7.0,
        })
        lr.run_ledger.append({"event_type": "vast_rental_disabled", "reason": "Vast deletion or cost unconfirmed"})
        lr.run_ledger.append({"event_type": "run_status", "status": "needs_investigation", "reason": "salvage ssh 255"})

        stopped_inst = [{"id": 889, "label": b8_label, "actual_status": "exited", "intended_status": "stopped"}]
        destroyed = []
        copied = []

        def fake_copy(instance_id, remote_path, local_dest):
            copied.append((instance_id, remote_path))
            out = Path(local_dest) / "cycle-0005" / "train" / "train.log"
            out.parent.mkdir(parents=True, exist_ok=True)
            out.write_text("salvaged\n", encoding="utf-8")

        with (
            mock.patch("scripts.vast.zero.zero_vast.check_auth_and_list_instances", return_value=(True, stopped_inst)),
            mock.patch("scripts.vast.common.common.copy", side_effect=fake_copy),
            mock.patch("scripts.vast.common.common.destroy", side_effect=destroyed.append),
            mock.patch("time.time", return_value=5000.0),
        ):
            lr.extend(add_vast_budget_usd=0.0)

        self.assertEqual(copied, [(889, f"/workspace/az/{b8_label}")])
        self.assertEqual(destroyed, [889])
        self.assertTrue((b8_dir / "salvage" / "cycle-0005" / "train" / "train.log").is_file())
        after_ext = lr.run_ledger.derive_state()
        self.assertEqual(after_ext.run_status, "interrupted")
        self.assertIsNone(after_ext.vast_disabled_reason)
        # Completed candidate b0008 must be re-queued preserving final_network_path/rental, while incomplete b0007 stays held.
        self.assertEqual(after_ext.training_branches["b0008"].verdict, "queued")
        self.assertIsNone(after_ext.training_branches["b0008"].reason)
        self.assertEqual(after_ext.training_branches["b0008"].final_network_path, str(b8_final))
        self.assertEqual(after_ext.training_branches["b0008"].rental.get("phase"), "destroyed")
        self.assertEqual(after_ext.training_branches["b0007"].verdict, "held")

        # Next run() screens b0008 without querying offers or renting.
        minase_bin = lr.directory / "bin/minase"
        minase_bin.write_text(
            f"#!{sys.executable}\n"
            "import hashlib, json, pathlib, sys\n"
            "args = sys.argv[1:]\n"
            "if '--resume' in args:\n"
            "  run_dir = pathlib.Path(args[args.index('--resume') + 1])\n"
            "  pairs = int(args[args.index('--target-pairs') + 1])\n"
            "  seed = json.loads((run_dir / 'manifest.json').read_text())['seed']\n"
            "  inv = json.loads((run_dir / 'invocations.json').read_text())\n"
            "  inv.append({'target_pairs': pairs})\n"
            "  (run_dir / 'invocations.json').write_text(json.dumps(inv))\n"
            "else:\n"
            "  run_dir = pathlib.Path(args[args.index('--run-dir') + 1])\n"
            "  (run_dir / 'pairs').mkdir(parents=True, exist_ok=True)\n"
            "  seed = int(args[args.index('--seed') + 1])\n"
            "  pairs = int(args[args.index('--pairs') + 1])\n"
            "  opts = [o.split('=', 1) for o in [args[i + 1] for i, a in enumerate(args) if a == '--candidate-option']]\n"
            "  nn_path = dict(opts)['NnModel']\n"
            "  nn_sha = hashlib.sha256(pathlib.Path(nn_path).read_bytes()).hexdigest()\n"
            "  (run_dir / 'manifest.json').write_text(json.dumps({\n"
            "    'seed': seed, 'rules_source': 'lishogi', 'max_ply': 4096, 'mode': {'kind': 'elo', 'pairs': pairs},\n"
            "    'candidate': {'identity': {'kind': 'commit', 'hash': args[args.index('--candidate') + 1].removeprefix('commit:')},\n"
            "                  'options': opts, 'limit': {'nodes': 800}, 'network_sha256': nn_sha},\n"
            "    'baseline': {'identity': {'kind': 'commit', 'hash': args[args.index('--baseline') + 1].removeprefix('commit:')},\n"
            "                 'limit': {'nodes': 500}},\n"
            "  }))\n"
            "  (run_dir / 'invocations.json').write_text(json.dumps([{'target_pairs': pairs}]))\n"
            "(run_dir / 'summary.json').write_text(json.dumps({'active_wall_time_ns': 1000, 'interrupted': False, 'invocation_active': False}))\n"
            "for i in range(1, pairs + 1):\n"
            "  cat = 4 if (i % 10) < 4 else 0\n"
            "  term = {'kind': 'adjudicated_win', 'winner': 'black', 'reason': 'royal_capture'}\n"
            "  pair = {'pair_number': i, 'category': cat, 'opening': {'seed': seed + i, 'moves': []}, 'games': [{'termination': term}, {'termination': term}]}\n"
            "  (run_dir / 'pairs' / f'{i:020d}.json').write_text(json.dumps(pair))\n",
            encoding="utf-8",
        )
        minase_bin.chmod(0o755)
        lr.config["minase_sha256"] = hashlib.sha256(minase_bin.read_bytes()).hexdigest()
        (lr.directory / "config.json").write_text(json.dumps(lr.config) + "\n", encoding="utf-8")
        fake_bin = self.root / "ext-cand-bin"
        fake_bin.mkdir()
        (fake_bin / "compute").write_text("#!/bin/sh\nexec \"$@\"\n", encoding="utf-8")
        (fake_bin / "compute").chmod(0o755)
        exhausted_omp = session.SessionResult(
            output=session.TrainingSessionOutput(outcome="exhausted", branches=(), reason="done", out_of_scope_ideas=None),
            cost_usd=0.05, failure=None, cost_verified=True,
        )
        with (
            self._no_external_measurement(fake_bin),
            mock.patch("scripts.vast.zero.zero_vast.check_auth_and_list_instances", return_value=(True, [])),
            mock.patch("scripts.vast.zero.rental.list_offers", side_effect=AssertionError("must not query offers")) as offers_mock,
            mock.patch("scripts.vast.zero.rental.run_branch", side_effect=AssertionError("must not rent")) as rent_mock,
            mock.patch("scripts.loop.session.run_omp_session", return_value=exhausted_omp),
        ):
            lr.run()
        offers_mock.assert_not_called()
        rent_mock.assert_not_called()
        done = lr.status()
        self.assertEqual(done["training_branches"]["b0008"]["verdict"], "ranked")
        self.assertIsNotNone(done["training_branches"]["b0008"]["screening"])
        self.assertEqual(done["training_branches"]["b0007"]["verdict"], "held")

    def test_extend_requeues_completed_held_candidate_when_one_ranking_slot_completed(self):
        lr = self._build_started_training_loop_runner("ext-cand-1rk-ws", "extcand1rk")
        self._register_screened_controls_with_raw_blobs(lr, "extcand1rk")
        settings = lr.kind_defs["training"].settings["control_settings"]
        lr.run_ledger.append({
            "event_type": "training_branch_updated",
            "branch_id": "control-1",
            "ranking": {"summary": {"pairs": [], "attempted_pairs": 400, "valid_pairs": 400,
                                    "discarded_pairs": 0, "engine_failures": 0, "score_rate": 0.17,
                                    "held": False, "hold_reason": None}},
        })
        lr.run_ledger.append({
            "event_type": "training_branch_registered",
            "branch_id": "b0001",
            "settings": settings,
            "generation_seed_offset": 30_000_000,
            "train_seed_base": 3_000_000,
            "verdict": "ranked",
            "final_network_path": str(self.az / "b0001.onnx"),
            "ranking": {"summary": {"pairs": [], "attempted_pairs": 400, "valid_pairs": 400,
                                    "discarded_pairs": 0, "engine_failures": 0, "score_rate": 0.50,
                                    "held": False, "hold_reason": None}},
        })
        b1_eval = lr.directory / "training" / "b0001" / "evaluation"
        b1_eval.mkdir(parents=True, exist_ok=True)
        (b1_eval / "invocations.json").write_text(json.dumps([{"target_pairs": 100}, {"target_pairs": 400}]), encoding="utf-8")
        lr.run_ledger.append({
            "event_type": "training_branch_registered",
            "branch_id": "b0002",
            "settings": settings,
            "generation_seed_offset": 35_000_000,
            "train_seed_base": 3_500_000,
            "verdict": "screened",
            "final_network_path": str(self.az / "b0002.onnx"),
        })
        b2_eval = lr.directory / "training" / "b0002" / "evaluation"
        b2_eval.mkdir(parents=True, exist_ok=True)
        (b2_eval / "invocations.json").write_text(json.dumps([{"target_pairs": 399}]), encoding="utf-8")
        lr.run_ledger.append({
            "event_type": "training_branch_registered",
            "branch_id": "b0011",
            "settings": settings,
            "generation_seed_offset": 40_000_000,
            "train_seed_base": 4_000_000,
            "verdict": "held",
            "final_network_path": str(self.az / "b0011.onnx"),
            "result": {"completed_cycles": 2, "all_cycles_complete": True, "final_network_path": str(self.az / "b0011.onnx"),
                       "actual_cost_usd": 2.0, "destroyed": True, "held_reason": "salvage failed"},
            "reason": "salvage failed",
        })
        lr.run_ledger.append({"event_type": "run_status", "status": "interrupted"})
        with mock.patch("scripts.vast.zero.zero_vast.check_auth_and_list_instances", return_value=(True, [])):
            lr.extend(add_vast_budget_usd=0.0)
        state = lr.run_ledger.derive_state()
        self.assertEqual(state.training_branches["b0011"].verdict, "queued")
        self.assertIsNone(state.training_branches["b0011"].reason)

    def test_extend_keeps_disabled_training_disabled_while_requeuing_completed_candidate_during_mid_ranking(self):
        lr = self._build_started_training_loop_runner("ext-mid-rk-ws", "extmidrk")
        self._register_screened_controls_with_raw_blobs(lr, "extmidrk")
        settings = lr.kind_defs["training"].settings["control_settings"]
        c2_eval = lr.directory / "training" / "control-2" / "evaluation"
        c2_eval.mkdir(parents=True, exist_ok=True)
        (c2_eval / "invocations.json").write_text(json.dumps([{"target_pairs": 400}]), encoding="utf-8")
        lr.run_ledger.append({
            "event_type": "training_branch_registered",
            "branch_id": "b0008",
            "settings": settings,
            "generation_seed_offset": 30_000_000,
            "train_seed_base": 3_000_000,
            "verdict": "screened",
            "final_network_path": str(self.az / "b0008.onnx"),
        })
        b8_eval = lr.directory / "training" / "b0008" / "evaluation"
        b8_eval.mkdir(parents=True, exist_ok=True)
        (b8_eval / "invocations.json").write_text(json.dumps([{"target_pairs": 100}, {"target_pairs": 400}]), encoding="utf-8")
        lr.run_ledger.append({
            "event_type": "training_branch_registered",
            "branch_id": "b0011",
            "settings": settings,
            "generation_seed_offset": 40_000_000,
            "train_seed_base": 4_000_000,
            "verdict": "held",
            "final_network_path": str(self.az / "b0011.onnx"),
            "result": {"completed_cycles": 2, "all_cycles_complete": True, "final_network_path": str(self.az / "b0011.onnx"),
                       "actual_cost_usd": 2.0, "destroyed": True, "held_reason": "salvage timeout"},
            "reason": "salvage timeout",
        })
        lr.run_ledger.append({
            "event_type": "training_branch_registered",
            "branch_id": "b0006",
            "settings": settings,
            "generation_seed_offset": 42_000_000,
            "train_seed_base": 4_200_000,
            "verdict": "held",
            "final_network_path": str(self.az / "b0006.onnx"),
            "result": {"completed_cycles": 2, "all_cycles_complete": True, "final_network_path": str(self.az / "b0006.onnx"),
                       "actual_cost_usd": 1.8, "destroyed": True, "held_reason": None},
            "screening": {"summary": {"score_rate": 0.95, "held": True, "hold_reason": "score rate above 0.90"}},
            "reason": "score rate above 0.90",
        })
        lr.run_ledger.append({
            "event_type": "training_branch_registered",
            "branch_id": "b0007",
            "settings": settings,
            "generation_seed_offset": 45_000_000,
            "train_seed_base": 4_500_000,
            "verdict": "held",
            "final_network_path": None,
            "result": {"completed_cycles": 0, "all_cycles_complete": False, "final_network_path": None,
                       "actual_cost_usd": 0.8, "destroyed": True, "held_reason": "rsync timeout"},
            "reason": "rsync timeout",
        })
        lr.run_ledger.append({"event_type": "session_finished", "kind": "training", "outcome": "failed"})
        lr.run_ledger.append({"event_type": "session_finished", "kind": "training", "outcome": "failed"})
        lr.run_ledger.append({"event_type": "run_status", "status": "interrupted"})
        with mock.patch("scripts.vast.zero.zero_vast.check_auth_and_list_instances", return_value=(True, [])):
            lr.extend(add_vast_budget_usd=0.0)
        state = lr.run_ledger.derive_state()
        self.assertIn("training", state.disabled_kinds)
        self.assertEqual(state.training_branches["b0011"].verdict, "queued")
        self.assertIsNone(state.training_branches["b0011"].reason)
        self.assertEqual(state.training_branches["b0006"].verdict, "held")
        self.assertEqual(state.training_branches["b0007"].verdict, "held")

    def test_extend_does_not_requeue_completed_held_candidate_when_all_ranking_slots_started(self):
        lr = self._build_started_training_loop_runner("ext-full-rk-ws", "extfullrk")
        self._register_screened_controls_with_raw_blobs(lr, "extfullrk")
        settings = lr.kind_defs["training"].settings["control_settings"]
        lr.run_ledger.append({
            "event_type": "training_branch_registered",
            "branch_id": "b0001",
            "settings": settings,
            "generation_seed_offset": 30_000_000,
            "train_seed_base": 3_000_000,
            "verdict": "ranked",
            "final_network_path": str(self.az / "b0001.onnx"),
            "ranking": {"summary": {"pairs": [], "attempted_pairs": 400, "valid_pairs": 400,
                                    "discarded_pairs": 0, "engine_failures": 0, "score_rate": 0.55,
                                    "held": False, "hold_reason": None}},
        })
        lr.run_ledger.append({
            "event_type": "training_branch_registered",
            "branch_id": "b0002",
            "settings": settings,
            "generation_seed_offset": 35_000_000,
            "train_seed_base": 3_500_000,
            "verdict": "screened",
            "final_network_path": str(self.az / "b0002.onnx"),
        })
        b2_eval = lr.directory / "training" / "b0002" / "evaluation"
        b2_eval.mkdir(parents=True, exist_ok=True)
        (b2_eval / "invocations.json").write_text(json.dumps([{"target_pairs": 100}, {"target_pairs": 400}]), encoding="utf-8")
        lr.run_ledger.append({
            "event_type": "training_branch_registered",
            "branch_id": "b0011",
            "settings": settings,
            "generation_seed_offset": 40_000_000,
            "train_seed_base": 4_000_000,
            "verdict": "held",
            "final_network_path": str(self.az / "b0011.onnx"),
            "result": {"completed_cycles": 2, "all_cycles_complete": True, "final_network_path": str(self.az / "b0011.onnx"),
                       "actual_cost_usd": 2.0, "destroyed": True, "held_reason": "salvage failed"},
            "reason": "salvage failed",
        })
        lr.run_ledger.append({"event_type": "run_status", "status": "interrupted"})
        with mock.patch("scripts.vast.zero.zero_vast.check_auth_and_list_instances", return_value=(True, [])):
            lr.extend(add_vast_budget_usd=0.0)
        self.assertEqual(lr.run_ledger.derive_state().training_branches["b0011"].verdict, "held")

    def test_run_does_not_start_new_session_when_all_ranking_slots_started_even_with_long_deadline(self):
        lr = self._build_started_training_loop_runner("ext-full-run-ws", "extfullrun")
        for early in ("strength", "speed", "cleanup"):
            lr.run_ledger.append({"event_type": "kind_completed", "kind": early})
        eval_seed = lr.shared_ledger.allocate_seed("extfullrun", "training-evaluation")
        settings = lr.kind_defs["training"].settings["control_settings"]

        def make_pairs(wins, count=100):
            return [
                {"pair_number": i, "opening": {"seed": eval_seed + i, "moves": []}, "score": 1.0 if i <= wins else 0.0}
                for i in range(1, count + 1)
            ]

        for bid, wins, off, tseed in (("control-1", 15, 10_000_000, 1_000_000), ("control-2", 18, 20_000_000, 2_000_000)):
            c_path = self.az / f"minase-loop-extfullrun-{bid}" / "cycle-0005" / "train" / "model.onnx"
            c_path.parent.mkdir(parents=True, exist_ok=True)
            c_path.write_bytes(f"{bid}-onnx".encode())
            entry = {
                "event_type": "training_branch_registered",
                "branch_id": bid,
                "settings": settings,
                "generation_seed_offset": off,
                "train_seed_base": tseed,
                "verdict": "screened",
                "final_network_path": str(c_path),
                "screening": {
                    "summary": {
                        "pairs": make_pairs(wins, 100), "attempted_pairs": 100, "valid_pairs": 100,
                        "discarded_pairs": 0, "engine_failures": 0, "score_rate": wins / 100.0,
                        "held": False, "hold_reason": None,
                    },
                },
            }
            if bid == "control-1":
                entry["ranking"] = {
                    "summary": {
                        "pairs": make_pairs(68, 400), "attempted_pairs": 400, "valid_pairs": 400,
                        "discarded_pairs": 0, "engine_failures": 0, "score_rate": 68 / 400.0,
                        "held": False, "hold_reason": None,
                    },
                }
            lr.run_ledger.append(entry)

        # Slot 1 (b0001) already ranked; slot 2 (b0002) interrupted at 390/400 pairs, with deadline 2099 (> 19h).
        b1_path = self.az / "minase-loop-extfullrun-b0001" / "cycle-0005" / "train" / "model.onnx"
        b1_path.parent.mkdir(parents=True, exist_ok=True)
        b1_path.write_bytes(b"b1-onnx")
        lr.run_ledger.append({
            "event_type": "training_branch_registered",
            "branch_id": "b0001",
            "settings": settings,
            "generation_seed_offset": 30_000_000,
            "train_seed_base": 3_000_000,
            "verdict": "ranked",
            "final_network_path": str(b1_path),
            "screening": {
                "summary": {
                    "pairs": make_pairs(65, 100), "attempted_pairs": 100, "valid_pairs": 100,
                    "discarded_pairs": 0, "engine_failures": 0, "score_rate": 0.65,
                    "held": False, "hold_reason": None,
                },
            },
            "ranking": {
                "summary": {
                    "pairs": make_pairs(260, 400), "attempted_pairs": 400, "valid_pairs": 400,
                    "discarded_pairs": 0, "engine_failures": 0, "score_rate": 0.65,
                    "held": False, "hold_reason": None,
                },
            },
        })

        b2_path = self.az / "minase-loop-extfullrun-b0002" / "cycle-0005" / "train" / "model.onnx"
        b2_path.parent.mkdir(parents=True, exist_ok=True)
        b2_bytes = b"b2-onnx" * 10
        b2_path.write_bytes(b2_bytes)
        lr.run_ledger.append({
            "event_type": "training_branch_registered",
            "branch_id": "b0002",
            "settings": settings,
            "generation_seed_offset": 35_000_000,
            "train_seed_base": 3_500_000,
            "verdict": "screened",
            "final_network_path": str(b2_path),
            "screening": {
                "summary": {
                    "pairs": make_pairs(60, 100), "attempted_pairs": 100, "valid_pairs": 100,
                    "discarded_pairs": 0, "engine_failures": 0, "score_rate": 0.60,
                    "held": False, "hold_reason": None,
                },
            },
        })
        b2_edir = lr.directory / "training" / "b0002" / "evaluation"
        (b2_edir / "pairs").mkdir(parents=True, exist_ok=True)
        (b2_edir / "manifest.json").write_text(json.dumps({
            "seed": eval_seed, "rules_source": "lishogi", "max_ply": 4096,
            "mode": {"kind": "elo", "pairs": 400},
            "candidate": {
                "identity": {"kind": "commit", "hash": lr.kind_defs["training"].settings["mcts_commit"]},
                "options": [
                    ["NnModel", str(b2_path)],
                    ["NnBatchSize", "16"],
                    ["NnCacheDir", str(lr.directory / "training" / "b0002" / "trt-cache")],
                ],
                "limit": {"nodes": 800},
                "network_sha256": hashlib.sha256(b2_bytes).hexdigest(),
            },
            "baseline": {
                "identity": {"kind": "commit", "hash": lr.kind_defs["training"].settings["alphabeta_commit"]},
                "limit": {"nodes": 500},
            },
        }), encoding="utf-8")
        (b2_edir / "invocations.json").write_text(json.dumps([{"target_pairs": 100}, {"target_pairs": 400}]), encoding="utf-8")
        (b2_edir / "summary.json").write_text(json.dumps({
            "active_wall_time_ns": 1000, "interrupted": True, "invocation_active": True,
        }), encoding="utf-8")
        term = {"kind": "adjudicated_win", "winner": "black", "reason": "royal_capture"}
        for i in range(1, 391):
            cat = 4 if ((i - 1) % 100) < 60 else 0
            (b2_edir / "pairs" / f"{i:020d}.json").write_text(json.dumps({
                "pair_number": i, "category": cat, "opening": {"seed": eval_seed + i, "moves": []},
                "games": [{"termination": term}, {"termination": term}],
            }), encoding="utf-8")

        minase_bin = lr.directory / "bin/minase"
        minase_bin.write_text(
            f"#!{sys.executable}\n"
            "import json, pathlib, sys\n"
            "args = sys.argv[1:]\n"
            "run_dir = pathlib.Path(args[args.index('--resume') + 1])\n"
            "inv = json.loads((run_dir / 'invocations.json').read_text())\n"
            "pairs = inv[-1]['target_pairs']\n"
            "inv.append({'target_pairs': pairs})\n"
            "(run_dir / 'invocations.json').write_text(json.dumps(inv))\n"
            "seed = json.loads((run_dir / 'manifest.json').read_text())['seed']\n"
            "(run_dir / 'summary.json').write_text(json.dumps({'active_wall_time_ns': 2000, 'interrupted': True, 'invocation_active': False}))\n"
            "term = {'kind': 'adjudicated_win', 'winner': 'black', 'reason': 'royal_capture'}\n"
            "for i in range(391, pairs + 1):\n"
            "  (run_dir / 'pairs' / f'{i:020d}.json').write_text(json.dumps({'pair_number': i, 'category': 4, 'opening': {'seed': seed + i, 'moves': []}, 'games': [{'termination': term}, {'termination': term}]}))\n",
            encoding="utf-8",
        )
        minase_bin.chmod(0o755)
        lr.config["minase_sha256"] = hashlib.sha256(minase_bin.read_bytes()).hexdigest()
        (lr.directory / "config.json").write_text(json.dumps(lr.config) + "\n", encoding="utf-8")
        fake_bin = self.root / "ext-full-run-bin"
        fake_bin.mkdir()
        (fake_bin / "compute").write_text("#!/bin/sh\nexec \"$@\"\n", encoding="utf-8")
        (fake_bin / "compute").chmod(0o755)

        with (
            self._no_external_measurement(fake_bin),
            mock.patch("scripts.vast.zero.zero_vast.check_auth_and_list_instances", return_value=(True, [])),
            mock.patch("scripts.loop.session.run_omp_session", side_effect=AssertionError("must not start new session")),
        ):
            lr.run()
        done = lr.status()
        self.assertEqual(done["status"], "completed")
        self.assertEqual(done["training_branches"]["b0002"]["verdict"], "ranked")

    def test_extend_does_not_requeue_completed_held_candidate_after_training_kind_completed(self):
        lr = self._build_started_training_loop_runner("ext-done-tr-ws", "extdonetr")
        self._register_screened_controls_with_raw_blobs(lr, "extdonetr")
        settings = lr.kind_defs["training"].settings["control_settings"]
        lr.run_ledger.append({
            "event_type": "training_branch_registered",
            "branch_id": "b0008",
            "settings": settings,
            "generation_seed_offset": 40_000_000,
            "train_seed_base": 4_000_000,
            "verdict": "held",
            "final_network_path": str(self.az / "b0008.onnx"),
            "result": {"completed_cycles": 2, "all_cycles_complete": True, "final_network_path": str(self.az / "b0008.onnx"),
                       "actual_cost_usd": 2.0, "destroyed": True, "held_reason": "salvage failed"},
            "reason": "salvage failed",
        })
        lr.run_ledger.append({"event_type": "kind_completed", "kind": "training", "decision": "training finished"})
        lr.run_ledger.append({"event_type": "run_status", "status": "interrupted"})
        with mock.patch("scripts.vast.zero.zero_vast.check_auth_and_list_instances", return_value=(True, [])):
            lr.extend(add_vast_budget_usd=0.0)
        self.assertEqual(lr.run_ledger.derive_state().training_branches["b0008"].verdict, "held")

    def test_extend_rejects_malformed_ranking_invocations_before_updating_config_or_enabling_rentals(self):
        for idx, bad_payload in enumerate(('{"target_pairs": 400}', '[{}]', '[{"target_pairs": true}]')):
            lr_bad = self._build_started_training_loop_runner(f"ext-bad-inv-{idx}-ws", f"extbadinv{idx}")
            self._register_screened_controls_with_raw_blobs(lr_bad, f"extbadinv{idx}")
            settings = lr_bad.kind_defs["training"].settings["control_settings"]
            before_cfg = json.loads((lr_bad.directory / "config.json").read_text(encoding="utf-8"))
            lr_bad.run_ledger.append({
                "event_type": "training_branch_registered",
                "branch_id": "b0001",
                "settings": settings,
                "generation_seed_offset": 30_000_000,
                "train_seed_base": 3_000_000,
                "verdict": "screened",
                "final_network_path": str(self.az / "b0001.onnx"),
            })
            bad_eval = lr_bad.directory / "training" / "b0001" / "evaluation"
            bad_eval.mkdir(parents=True, exist_ok=True)
            (bad_eval / "invocations.json").write_text(bad_payload, encoding="utf-8")
            lr_bad.run_ledger.append({"event_type": "vast_rental_disabled", "reason": "prior vast error"})
            lr_bad.run_ledger.append({"event_type": "run_status", "status": "interrupted"})
            with mock.patch("scripts.vast.zero.zero_vast.check_auth_and_list_instances", return_value=(True, [])):
                with self.assertRaises(ValueError):
                    lr_bad.extend(add_vast_budget_usd=5.0)
            after_cfg = json.loads((lr_bad.directory / "config.json").read_text(encoding="utf-8"))
            self.assertEqual(after_cfg, before_cfg)
            self.assertEqual(lr_bad.run_ledger.derive_state().vast_disabled_reason, "prior vast error")

    def test_extend_and_run_preserves_interrupted_ranking_slot_when_two_requeued_candidates_outscore_it(self):
        lr = self._build_started_training_loop_runner("ext-e2e-open-ws", "exte2eopen")
        for early in ("strength", "speed", "cleanup"):
            lr.run_ledger.append({"event_type": "kind_completed", "kind": early})
        eval_seed = lr.shared_ledger.allocate_seed("exte2eopen", "training-evaluation")
        settings = lr.kind_defs["training"].settings["control_settings"]
        base_dir = lr.kind_defs["training"].settings["base_cycles_dir"]
        base_sha = hashlib.sha256((self.az / f"{base_dir}/cycle-0003/train/model.onnx").read_bytes()).hexdigest()

        def make_pairs(wins, count=100):
            return [
                {"pair_number": i, "opening": {"seed": eval_seed + i, "moves": []}, "score": 1.0 if i <= wins else 0.0}
                for i in range(1, count + 1)
            ]

        for bid, wins, off, tseed in (("control-1", 15, 10_000_000, 1_000_000), ("control-2", 18, 20_000_000, 2_000_000)):
            c_path = self.az / f"minase-loop-exte2eopen-{bid}" / "cycle-0005" / "train" / "model.onnx"
            c_path.parent.mkdir(parents=True, exist_ok=True)
            c_path.write_bytes(f"{bid}-onnx".encode())
            entry = {
                "event_type": "training_branch_registered",
                "branch_id": bid,
                "settings": settings,
                "generation_seed_offset": off,
                "train_seed_base": tseed,
                "verdict": "screened",
                "final_network_path": str(c_path),
                "screening": {
                    "summary": {
                        "pairs": make_pairs(wins, 100), "attempted_pairs": 100, "valid_pairs": 100,
                        "discarded_pairs": 0, "engine_failures": 0, "score_rate": wins / 100.0,
                        "held": False, "hold_reason": None,
                    },
                },
            }
            if bid == "control-1":
                entry["ranking"] = {
                    "summary": {
                        "pairs": make_pairs(68, 400), "attempted_pairs": 400, "valid_pairs": 400,
                        "discarded_pairs": 0, "engine_failures": 0, "score_rate": 68 / 400.0,
                        "held": False, "hold_reason": None,
                    },
                }
            lr.run_ledger.append(entry)

        # Register b0008 (screened 65%, interrupted mid-ranking at 213/400 pairs) and b0009 (screened 55%, 100 pairs).
        for bid, wins, off, tseed, target_hist, done_on_disk in (
            ("b0008", 65, 30_000_000, 3_000_000, [{"target_pairs": 100}, {"target_pairs": 400}], 213),
            ("b0009", 55, 35_000_000, 3_500_000, [{"target_pairs": 100}], 100),
        ):
            net_path = self.az / f"minase-loop-exte2eopen-{bid}" / "cycle-0005" / "train" / "model.onnx"
            net_path.parent.mkdir(parents=True, exist_ok=True)
            net_bytes = f"{bid}-onnx".encode() * 10
            net_path.write_bytes(net_bytes)
            lr.run_ledger.append({
                "event_type": "training_branch_registered",
                "branch_id": bid,
                "settings": settings,
                "generation_seed_offset": off,
                "train_seed_base": tseed,
                "verdict": "screened",
                "final_network_path": str(net_path),
                "screening": {
                    "summary": {
                        "pairs": make_pairs(wins, 100), "attempted_pairs": 100, "valid_pairs": 100,
                        "discarded_pairs": 0, "engine_failures": 0, "score_rate": wins / 100.0,
                        "held": False, "hold_reason": None,
                    },
                },
            })
            edir = lr.directory / "training" / bid / "evaluation"
            (edir / "pairs").mkdir(parents=True, exist_ok=True)
            opts = [
                ["NnModel", str(net_path)],
                ["NnBatchSize", "16"],
                ["NnCacheDir", str(lr.directory / "training" / bid / "trt-cache")],
            ]
            (edir / "manifest.json").write_text(json.dumps({
                "seed": eval_seed, "rules_source": "lishogi", "max_ply": 4096,
                "mode": {"kind": "elo", "pairs": target_hist[-1]["target_pairs"]},
                "candidate": {
                    "identity": {"kind": "commit", "hash": lr.kind_defs["training"].settings["mcts_commit"]},
                    "options": opts, "limit": {"nodes": 800},
                    "network_sha256": hashlib.sha256(net_bytes).hexdigest(),
                },
                "baseline": {
                    "identity": {"kind": "commit", "hash": lr.kind_defs["training"].settings["alphabeta_commit"]},
                    "limit": {"nodes": 500},
                },
            }), encoding="utf-8")
            (edir / "invocations.json").write_text(json.dumps(target_hist), encoding="utf-8")
            (edir / "summary.json").write_text(json.dumps({
                "active_wall_time_ns": 1000, "interrupted": bid == "b0008", "invocation_active": bid == "b0008",
            }), encoding="utf-8")
            term = {"kind": "adjudicated_win", "winner": "black", "reason": "royal_capture"}
            for i in range(1, done_on_disk + 1):
                cat = 4 if ((i - 1) % 100) < wins else 0
                (edir / "pairs" / f"{i:020d}.json").write_text(json.dumps({
                    "pair_number": i, "category": cat, "opening": {"seed": eval_seed + i, "moves": []},
                    "games": [{"termination": term}, {"termination": term}],
                }), encoding="utf-8")

        # Populate all completed NAS cycles (4 and 5) for TWO held candidates (b0011=75%, b0012=70%), both beating b0008=65%.
        for bid, off, tseed, inst in (("b0011", 40_000_000, 4_000_000, 910), ("b0012", 45_000_000, 4_500_000, 911)):
            label = f"minase-loop-exte2eopen-{bid}"
            prev_sha = base_sha
            for cyc in (4, 5):
                cdir = self.az / label / f"cycle-{cyc:04d}"
                for sub in ("selfplay", "train", "check"):
                    (cdir / sub).mkdir(parents=True, exist_ok=True)
                (cdir / "selfplay/chunk-00000.mnsd").write_bytes(f"{bid}c{cyc}-mnsd".encode() * 20)
                (cdir / "selfplay/summary.json").write_text(
                    json.dumps({"games": 50, "chunks": 1, "training_positions": 2500,
                                "target_positions": 2500, "training_files": ["chunk-00000.mnsd"]}) + "\n",
                    encoding="utf-8",
                )
                net_bytes = f"{bid}c{cyc}-onnx".encode() * 20
                net_sha = hashlib.sha256(net_bytes).hexdigest()
                (cdir / "train/model.onnx").write_bytes(net_bytes)
                (cdir / "train/checkpoint.pt").write_bytes(b"ckpt" * 20)
                (cdir / "train/summary.json").write_text(
                    json.dumps({"cycle": cyc, "network_sha256": net_sha, "config": {"seed": tseed + cyc}}) + "\n",
                    encoding="utf-8",
                )
                (cdir / "check/pytorch.json").write_text('{"positions": 16}\n', encoding="utf-8")
                pub = self.az / "nets" / label / f"cycle-{cyc:04d}.onnx"
                pub.parent.mkdir(parents=True, exist_ok=True)
                pub.write_bytes(net_bytes)
                with (self.az / f"{label}.jsonl").open("a", encoding="utf-8") as f:
                    f.write(json.dumps({
                        **settings, "cycle": cyc, "cycles_dir": label,
                        "base_cycles_dir": base_dir, "branch_from": 3,
                        "generation_commit": lr.config["start_commit"], "trainer_commit": lr.config["start_commit"],
                        "generation_seed_offset": off,
                        "generation": {"seed": cyc * 10**9 + off, "network_sha256": prev_sha},
                        "network_sha256": net_sha, "machine": {"vast_instance": inst},
                    }) + "\n")
                with (self.az / f"{label}-sessions.jsonl").open("a", encoding="utf-8") as f:
                    f.write(json.dumps({"cycle": cyc}) + "\n")
                prev_sha = net_sha

            final_net = self.az / label / "cycle-0005/train/model.onnx"
            res_id = f"exte2eopen:{bid}"
            lr.shared_ledger.reserve_vast_budget(
                reservation_id=res_id, run_name="exte2eopen", amount_usd=7.0,
                run_budget_usd=60.0, external_rl3_spent_usd=0.0,
            )
            lr.shared_ledger.settle_vast_budget(reservation_id=res_id, actual_cost_usd=2.4)
            lr.run_ledger.append({
                "event_type": "training_branch_registered",
                "branch_id": bid,
                "settings": settings,
                "generation_seed_offset": off,
                "train_seed_base": tseed,
                "verdict": "held",
                "final_network_path": str(final_net),
                "rental": {"reservation_id": res_id, "backend": "vast", "phase": "destroyed"},
                "result": {"completed_cycles": 2, "all_cycles_complete": True, "final_network_path": str(final_net),
                           "actual_cost_usd": 2.4, "destroyed": True, "held_reason": "salvage timeout"},
                "reason": "salvage timeout",
            })
            lr.run_ledger.append({"event_type": "vast_reconciled", "reservation_id": res_id})
        lr.run_ledger.append({"event_type": "run_status", "status": "interrupted"})

        # Set current deadline 15h from now (< 19h self-stop threshold so no new session starts, >= 3h for ranking).
        from datetime import datetime, timedelta, timezone
        near_deadline = (datetime.now(timezone.utc) + timedelta(hours=15)).isoformat()
        lr.config["deadline"] = (datetime.now(timezone.utc) + timedelta(hours=1)).isoformat()
        (lr.directory / "config.json").write_text(json.dumps(lr.config) + "\n", encoding="utf-8")

        with mock.patch("scripts.vast.zero.zero_vast.check_auth_and_list_instances", return_value=(True, [])):
            lr.extend(deadline=near_deadline, add_vast_budget_usd=0.0)
        self.assertEqual(lr.run_ledger.derive_state().training_branches["b0011"].verdict, "queued")
        self.assertEqual(lr.run_ledger.derive_state().training_branches["b0012"].verdict, "queued")

        minase_bin = lr.directory / "bin/minase"
        minase_bin.write_text(
            f"#!{sys.executable}\n"
            "import hashlib, json, pathlib, sys\n"
            "args = sys.argv[1:]\n"
            "if '--resume' in args:\n"
            "  run_dir = pathlib.Path(args[args.index('--resume') + 1])\n"
            "  inv = json.loads((run_dir / 'invocations.json').read_text())\n"
            "  if '--target-pairs' in args:\n"
            "    pairs = int(args[args.index('--target-pairs') + 1])\n"
            "  else:\n"
            "    pairs = inv[-1]['target_pairs']\n"
            "  inv.append({'target_pairs': pairs})\n"
            "  (run_dir / 'invocations.json').write_text(json.dumps(inv))\n"
            "  manifest = json.loads((run_dir / 'manifest.json').read_text())\n"
            "  manifest['mode']['pairs'] = pairs\n"
            "  (run_dir / 'manifest.json').write_text(json.dumps(manifest))\n"
            "  seed = manifest['seed']\n"
            "else:\n"
            "  run_dir = pathlib.Path(args[args.index('--run-dir') + 1])\n"
            "  (run_dir / 'pairs').mkdir(parents=True, exist_ok=True)\n"
            "  seed = int(args[args.index('--seed') + 1])\n"
            "  pairs = int(args[args.index('--pairs') + 1])\n"
            "  opts = [o.split('=', 1) for o in [args[i + 1] for i, a in enumerate(args) if a == '--candidate-option']]\n"
            "  nn_path = dict(opts)['NnModel']\n"
            "  nn_sha = hashlib.sha256(pathlib.Path(nn_path).read_bytes()).hexdigest()\n"
            "  (run_dir / 'manifest.json').write_text(json.dumps({\n"
            "    'seed': seed, 'rules_source': 'lishogi', 'max_ply': 4096, 'mode': {'kind': 'elo', 'pairs': pairs},\n"
            "    'candidate': {'identity': {'kind': 'commit', 'hash': args[args.index('--candidate') + 1].removeprefix('commit:')},\n"
            "                  'options': opts, 'limit': {'nodes': 800}, 'network_sha256': nn_sha},\n"
            "    'baseline': {'identity': {'kind': 'commit', 'hash': args[args.index('--baseline') + 1].removeprefix('commit:')},\n"
            "                 'limit': {'nodes': 500}},\n"
            "  }))\n"
            "  (run_dir / 'invocations.json').write_text(json.dumps([{'target_pairs': pairs}]))\n"
            "(run_dir / 'summary.json').write_text(json.dumps({'active_wall_time_ns': 1000, 'interrupted': False, 'invocation_active': False}))\n"
            "wins = 75 if 'b0011' in str(run_dir) else (70 if 'b0012' in str(run_dir) else (65 if 'b0008' in str(run_dir) else 55))\n"
            "term = {'kind': 'adjudicated_win', 'winner': 'black', 'reason': 'royal_capture'}\n"
            "for i in range(1, pairs + 1):\n"
            "  pfile = run_dir / 'pairs' / f'{i:020d}.json'\n"
            "  if not pfile.exists():\n"
            "    cat = 4 if ((i - 1) % 100) < wins else 0\n"
            "    pfile.write_text(json.dumps({'pair_number': i, 'category': cat, 'opening': {'seed': seed + i, 'moves': []}, 'games': [{'termination': term}, {'termination': term}]}))\n",
            encoding="utf-8",
        )
        minase_bin.chmod(0o755)
        lr.config["minase_sha256"] = hashlib.sha256(minase_bin.read_bytes()).hexdigest()
        (lr.directory / "config.json").write_text(json.dumps(lr.config) + "\n", encoding="utf-8")
        fake_bin = self.root / "ext-e2e-open-bin"
        fake_bin.mkdir()
        (fake_bin / "compute").write_text("#!/bin/sh\nexec \"$@\"\n", encoding="utf-8")
        (fake_bin / "compute").chmod(0o755)

        with (
            self._no_external_measurement(fake_bin),
            mock.patch("scripts.vast.zero.zero_vast.check_auth_and_list_instances", return_value=(True, [])),
            mock.patch("scripts.vast.zero.rental.list_offers", side_effect=AssertionError("must not query offers")),
            mock.patch("scripts.vast.zero.rental.run_branch", side_effect=AssertionError("must not rent")),
            mock.patch("scripts.loop.session.run_omp_session", side_effect=AssertionError("must not spawn session")),
        ):
            lr.run()

        done = lr.status()
        self.assertEqual(done["status"], "completed")
        # Interrupted first ranking slot b0008 (65%) must be preserved and resumed alongside #1 remaining b0011 (75%),
        # while b0012 (70%) and b0009 (55%) stay screened so total started rankings never exceed top_branches_to_extend=2.
        self.assertEqual(done["training_branches"]["b0008"]["verdict"], "ranked")
        self.assertEqual(done["training_branches"]["b0011"]["verdict"], "ranked")
        self.assertEqual(done["training_branches"]["b0012"]["verdict"], "screened")
        self.assertIsNone(done["training_branches"]["b0012"]["ranking"])
        self.assertEqual(done["training_branches"]["b0009"]["verdict"], "screened")
        self.assertIsNone(done["training_branches"]["b0009"]["ranking"])


if __name__ == "__main__":
    unittest.main()
