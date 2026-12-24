#!/usr/bin/env python3
"""Spec-first tests for Phase 5: training_branch kind, fixed-opponent evaluation, bootstrap CI, and vast loop integration."""

from dataclasses import replace
import hashlib
import json
import os
from pathlib import Path
import shutil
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
    def test_loads_all_four_kinds_in_order_and_validates_training_branch(self):
        loaded = kinds.load_kinds_dir(REPO_ROOT / "scripts/loop/kinds")
        self.assertEqual([k.name for k in loaded], ["strength", "speed", "cleanup", "training"])
        training = loaded[3]
        self.assertEqual(training.strategy, kinds.Strategy.TRAINING_BRANCH)
        self.assertEqual(training.commit_types, ())
        self.assertEqual(training.allowed_paths, ())
        self.assertEqual(training.settings["cycles_per_branch"], 10)
        self.assertEqual(training.settings["branch_from"], 100)
        self.assertEqual(training.settings["screening_pairs"], 100)
        self.assertEqual(training.settings["ranking_pairs"], 400)
        self.assertEqual(training.settings["top_branches_to_extend"], 2)

        with tempfile.TemporaryDirectory() as tmp:
            bad = Path(tmp) / "bad.toml"
            bad.write_text(
                'name = "training"\norder = 4\nstrategy = "training_branch"\n'
                'commit_types = []\nallowed_paths = []\nexcluded_paths = []\nforbid_time_params_in = []\n',
                encoding="utf-8",
            )
            with self.assertRaises(kinds.KindConfigError):
                kinds.load_kind_file(bad)

            base_toml = (REPO_ROOT / "scripts/loop/kinds/training.toml").read_text(encoding="utf-8")
            for invalid_override in (
                ('top_branches_to_extend = 2', 'top_branches_to_extend = 3'),
                ('max_branches_per_session = 3', 'max_branches_per_session = 4'),
                ('mcts_commit = "8e419486e7cf5c93bbefb4f856bc203f2213cd21"', 'mcts_commit = "HEAD"'),
                ('mcts_commit = "8e419486e7cf5c93bbefb4f856bc203f2213cd21"', f'mcts_commit = "{"f" * 40}"'),
                ('disk_gb = 100', 'disk_gb = 99'),
                ('mcts_simulations = 800', 'mcts_simulations = 400'),
            ):
                bad.write_text(base_toml.replace(*invalid_override), encoding="utf-8")
                with self.assertRaises(kinds.KindConfigError):
                    kinds.load_kind_file(bad)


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

    def test_discarded_5_percent_and_score_rate_10_and_90_percent_boundaries(self):
        # 5/100 discarded (exact 5%) with score_rate 20% -> valid (not held).
        d5 = write_pair_records(self.root / "d5", [None] * 5 + [4] * 19 + [0] * 76)
        eval_d5 = zero_eval.inspect_fixed_eval(d5)
        self.assertFalse(eval_d5.held)
        self.assertAlmostEqual(eval_d5.score_rate, 0.20, places=12)

        # 6/100 discarded (5.0% < 6.0%) -> held!
        d6 = write_pair_records(self.root / "d6", [None] * 6 + [4] * 19 + [0] * 75)
        eval_d6 = zero_eval.inspect_fixed_eval(d6)
        self.assertTrue(eval_d6.held)
        self.assertIn("discarded", eval_d6.hold_reason)

        # Score rate boundaries: exact 10% (10 wins of 100) and exact 90% (90 wins of 100) are NOT held.
        s10 = zero_eval.inspect_fixed_eval(write_pair_records(self.root / "s10", [4] * 10 + [0] * 90))
        self.assertFalse(s10.held)
        self.assertAlmostEqual(s10.score_rate, 0.10, places=12)
        s0975 = zero_eval.inspect_fixed_eval(write_pair_records(self.root / "s0975", [4] * 9 + [3] * 1 + [0] * 90))
        self.assertTrue(s0975.held)

        s90 = zero_eval.inspect_fixed_eval(write_pair_records(self.root / "s90", [4] * 90 + [0] * 10))
        self.assertFalse(s90.held)
        self.assertAlmostEqual(s90.score_rate, 0.90, places=12)
        s9025 = zero_eval.inspect_fixed_eval(write_pair_records(self.root / "s9025", [4] * 90 + [1] * 1 + [0] * 9))
        self.assertTrue(s9025.held)

    def test_paired_bootstrap_zero_upper_bound_discarded_bounds_and_top_two_selection(self):
        # Control 1: 20% score (20 pairs category=4, 80 pairs category=0).
        ctrl1_cats = [4] * 20 + [0] * 80
        # Control 2: 24% score (24 pairs category=4, 76 pairs category=0).
        ctrl2_cats = [4] * 24 + [0] * 76
        ctrl1 = zero_eval.inspect_fixed_eval(write_pair_records(self.root / "ctrl1", ctrl1_cats))
        ctrl2 = zero_eval.inspect_fixed_eval(write_pair_records(self.root / "ctrl2", ctrl2_cats))

        # Identical pair outcomes -> every difference is 0.0 -> CI is [0.0, 0.0] (upper == 0.0 is NOT dropped!).
        identical = zero_eval.inspect_fixed_eval(write_pair_records(self.root / "same", ctrl1_cats))
        ci_same = zero_eval.paired_bootstrap_vs_control(identical, ctrl1, seed=12345)
        self.assertEqual((ci_same.valid_both.mean, ci_same.valid_both.lower, ci_same.valid_both.upper), (0.0, 0.0, 0.0))
        self.assertFalse(ci_same.dropped)

        # Clearly worse branch: wins only 10 of ctrl1's 20 winning pairs -> every diff <= 0, 10 diffs == -1.0 -> upper < 0 -> dropped!
        worse = zero_eval.inspect_fixed_eval(write_pair_records(self.root / "worse", [4] * 10 + [0] * 90))
        ci_worse = zero_eval.paired_bootstrap_vs_control(worse, ctrl1, seed=12345)
        self.assertLess(ci_worse.valid_both.upper, 0.0)
        self.assertTrue(ci_worse.dropped)

        # One-sided discarded pairs: candidate has 2 discarded pairs where ctrl1 had 0 -> valid_both has 98 pairs,
        # while discarded_as_losses substitutes 0.0 (2 losses) and discarded_as_wins substitutes 1.0 (2 wins).
        one_disc = zero_eval.inspect_fixed_eval(
            write_pair_records(self.root / "one_disc", [4] * 22 + [None] * 2 + [0] * 76)
        )
        ci_disc = zero_eval.paired_bootstrap_vs_control(one_disc, ctrl1, seed=12345)
        self.assertEqual(ci_disc.valid_both.pair_count, 98)
        self.assertEqual(ci_disc.discarded_as_losses.pair_count, 100)
        self.assertEqual(ci_disc.discarded_as_wins.pair_count, 100)
        self.assertLess(ci_disc.discarded_as_losses.mean, ci_disc.discarded_as_wins.mean)

        # Mismatched opening seed must raise ValueError.
        wrong_seed = zero_eval.inspect_fixed_eval(write_pair_records(self.root / "wrong_seed", ctrl1_cats, seed=999))
        with self.assertRaisesRegex(ValueError, "opening"):
            zero_eval.paired_bootstrap_vs_control(wrong_seed, ctrl1, seed=12345)

        # Branch selection for 400-pair extension:
        # - b_only_one (22%) beats ctrl1 (20%) but NOT ctrl2 (24%) -> NOT selected!
        # - b_tie_ctrl2 (24%) ties ctrl2 (24%) -> NOT selected (must beat BOTH controls)!
        # - b_good1 (28%), b_good2 (35%), b_good3 (31%) all beat both controls -> top 2 are [b_good2, b_good3]!
        b_only_one = zero_eval.inspect_fixed_eval(write_pair_records(self.root / "b1", [4] * 22 + [0] * 78))
        b_tie_ctrl2 = zero_eval.inspect_fixed_eval(write_pair_records(self.root / "b2", [4] * 24 + [0] * 76))
        b_good1 = zero_eval.inspect_fixed_eval(write_pair_records(self.root / "b3", [4] * 28 + [0] * 72))
        b_good2 = zero_eval.inspect_fixed_eval(write_pair_records(self.root / "b4", [4] * 35 + [0] * 65))
        b_good3 = zero_eval.inspect_fixed_eval(write_pair_records(self.root / "b5", [4] * 31 + [0] * 69))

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

    def test_paired_bootstrap_matches_independent_reference_quantiles(self):
        # Construct 100 paired differences: 10x (-1.0), 15x (-0.5), 40x (0.0), 20x (+0.5), 15x (+1.0).
        ctrl_cats = [4] * 25 + [2] * 40 + [0] * 35
        cand_cats = [0] * 10 + [2] * 15 + [2] * 40 + [2] * 20 + [4] * 15
        ctrl = zero_eval.inspect_fixed_eval(write_pair_records(self.root / "ref_ctrl", ctrl_cats))
        cand = zero_eval.inspect_fixed_eval(write_pair_records(self.root / "ref_cand", cand_cats))
        ci = zero_eval.paired_bootstrap_vs_control(cand, ctrl, seed=20261224, replicates=10_000)
        self.assertEqual(ci.valid_both.pair_count, 100)
        self.assertAlmostEqual(ci.valid_both.mean, 0.075, places=12)
        self.assertAlmostEqual(ci.valid_both.lower, -0.03512499999999989, places=12)
        self.assertAlmostEqual(ci.valid_both.upper, 0.19, places=12)
        self.assertFalse(ci.dropped)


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
                        "claim": "4x sample multiplier",
                        "diagnosis": {
                            "condition": "RL-2 c100 extra",
                            "observed": "+230 Elo",
                            "reason": "test 4x sampling per cycle",
                        },
                        "settings": {"sample_multiplier": 4},
                    },
                ],
                "reason": None,
                "out_of_scope_ideas": None,
            }
        )
        parsed = session.parse_training_session_output(valid_payload, kind=training_kind)
        self.assertEqual(parsed.outcome, "submit")
        self.assertEqual(len(parsed.branches), 2)
        self.assertEqual(parsed.branches[0].settings["lr_schedule"], "cosine")

        # 4 branches (> 3), unknown setting key, or indivisible micro_batch_size must fail!
        too_many = json.loads(valid_payload)
        too_many["branches"] = too_many["branches"] * 2
        with self.assertRaises(session.SessionOutputError):
            session.parse_training_session_output(json.dumps(too_many), kind=training_kind)

        bad_key = json.loads(valid_payload)
        bad_key["branches"][0]["settings"] = {"trainer_commit": "f" * 40}
        with self.assertRaises(session.SessionOutputError):
            session.parse_training_session_output(json.dumps(bad_key), kind=training_kind)

        bad_batch = json.loads(valid_payload)
        bad_batch["branches"][0]["settings"] = {"batch_size": 256, "micro_batch_size": 100}
        with self.assertRaises(session.SessionOutputError):
            session.parse_training_session_output(json.dumps(bad_batch), kind=training_kind)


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
            target_base_dir="cycles-loop-rl3-base",
            last_cycle=3,
        )

    def test_minimum_vast_budget_requires_two_controls_plus_one_branch(self):
        offer = make_offer(dph_total=0.50, storage_cost=0.10, inet_down_cost=0.001, inet_up_cost=0.001)
        est = zero_vast.estimate_transfer_bytes(
            alphazero_root=self.az,
            base_cycles_dir="cycles-loop-rl3-base",
            branch_from=3,
            num_cycles=10,
            replay_buffer_games=300,
            commit=COMMIT,
        )
        quote = zero_vast.compute_reservation(
            offer,
            estimated_branch_hours=3.0,
            disk_gb=100,
            upload_bytes_cap=est.upload_bytes_cap,
            download_bytes_cap=est.download_bytes_cap,
        )
        # Positive budget below 3 * quote.total_usd must fail validation; >= 3 * quote.total_usd passes; 0.0 passes.
        with self.assertRaisesRegex(ValueError, "budget"):
            runner.validate_minimum_training_budget(
                colab_budget_cu=0.0,
                colab_balance_cu=None,
                colab_branch_cu=None,
                vast_budget_usd=3 * quote.total_usd - 0.01,
                available_vast_usd=3 * quote.total_usd - 0.01,
                offers=[offer],
                estimated_branch_hours=3.0,
                disk_gb=100,
                transfer_estimate=est,
            )
        runner.validate_minimum_training_budget(
            colab_budget_cu=0.0,
            colab_balance_cu=None,
            colab_branch_cu=None,
            vast_budget_usd=3 * quote.total_usd,
            available_vast_usd=3 * quote.total_usd,
            offers=[offer],
            estimated_branch_hours=3.0,
            disk_gb=100,
            transfer_estimate=est,
        )
        runner.validate_minimum_training_budget(
            colab_budget_cu=0.0,
            colab_balance_cu=None,
            colab_branch_cu=None,
            vast_budget_usd=0.0,
            available_vast_usd=0.0,
            offers=[],
            estimated_branch_hours=3.0,
            disk_gb=100,
            transfer_estimate=est,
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
            scale = target_pairs // 100
            cats = [4] * (wins * scale) + [0] * ((100 - wins) * scale)
            out_dir = self.root / "evals" / branch.branch_id
            write_pair_records(out_dir, cats, seed=seed)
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
        self.assertEqual(c1.settings, c2.settings)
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
        self.assertEqual(set(extended_400), {"control-1", "b0003", "b0001"})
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
        # Populate seed-ledger.jsonl with intervals at offset 20_000_000 and SharedLedger past 10**9.
        (self.az / "seed-ledger.jsonl").write_text(
            json.dumps(
                {
                    "name": "existing-0004-gen",
                    "seed": 4 * 10**9 + 1_000_000,
                    "games": 5000,
                    "low": 4 * 10**9 + 1_000_001,
                    "high": 4 * 10**9 + 1_005_000,
                }
            )
            + "\n",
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
        self.assertLessEqual(c1.generation_seed_offset, 10**9 - 1_000_000)
        self.assertNotEqual(c1.generation_seed_offset, 1_000_000)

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
                ).replace("replay_buffer_games = 1500000", "replay_buffer_games = 300")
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

    def test_recovery_handles_pre_reserve_crash_stopped_salvaged_instance_and_manual_user_deletion(self):
        offer = make_offer(dph_total=2.0, storage_cost=0.36, inet_down_cost=0.01, inet_up_cost=0.01)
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
            self.assertTrue(loop_runner._recover_training_rentals())
        self.assertEqual(loop_runner.run_ledger.derive_state().pending_vast_intents, {})
        self.assertEqual(loop_runner.run_ledger.derive_state().training_branches["control-1"].verdict, "queued")

        # Scenario 1b: Stopped instance with jobs_started=True and phase!="salvaged" MUST use common.copy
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
            self.assertFalse(loop_runner._recover_training_rentals())
        self.assertEqual(destroyed_999, [])
        # Once common.copy succeeds, recovery copies only /workspace/az/minase-loop-rec1-b0099, accounts downloaded bytes, and destroys 999!
        copied_calls = []

        def fake_copy(inst_id, src, dst):
            copied_calls.append((inst_id, src))
            dst.mkdir(parents=True, exist_ok=True)
            (dst / "artifact.bin").write_bytes(b"x" * 1000)

        with (
            mock.patch("scripts.vast.zero.zero_vast.check_auth_and_list_instances", return_value=(True, [unsalvaged_stopped])),
            mock.patch("scripts.vast.common.common.copy", side_effect=fake_copy),
            mock.patch("scripts.vast.common.common.destroy", side_effect=lambda i: destroyed_999.append(i)),
            mock.patch("time.time", return_value=4600.0),
        ):
            self.assertTrue(loop_runner._recover_training_rentals())
        self.assertEqual(copied_calls, [(999, "/workspace/az/minase-loop-rec1-b0099")])
        self.assertEqual(destroyed_999, [999])
        reloaded_j = vast_rental.TransferJournal.load(b99_dir / "transfers.json")
        self.assertEqual(reloaded_j.tracker.downloaded, 1000)

        # Scenario 2: Stopped instance whose rental already reached phase="salvaged" (SSH is down!).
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
            self.assertTrue(loop_runner._recover_training_rentals())
        self.assertEqual(destroyed_ids, [901])
        # Exact settled cost: Scenario 1b ($1.00 running + $0.025 stopped disk + 1000B*$0.01/1e9 transfer = $1.02500001)
        # + Scenario 2 ($2.00 running + $0.50 stopped disk + $0.10 transfer cap = $2.60) = $3.62500001 -> $56.37499999 remaining
        # (far below charging 11h stopped wall time at $2.00/h = $22.00!).
        rem_after_s2 = loop_runner.shared_ledger.available_vast_budget(
            run_name="rec1", run_budget_usd=60.0, external_rl3_spent_usd=0.0,
        )
        self.assertAlmostEqual(rem_after_s2, 60.0 - 1.02500001 - 2.60, places=12)

        # Scenario 3: Instance manually deleted by user after stop + 2FA re-auth must settle cleanly and unblock finish().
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

    def test_training_session_rejects_worktree_commit_and_eval_checks_pinned_harness_sha256(self):
        offer = make_offer(dph_total=0.5, storage_cost=0.1, inet_down_cost=0.001, inet_up_cost=0.001)
        loop_runner = self._build_started_training_loop_runner("guard-ws", "guard1")

        # Mark earlier kinds completed so run() enters training directly.
        for early in ("strength", "speed", "cleanup"):
            loop_runner.run_ledger.append({"event_type": "kind_completed", "kind": early, "decision": "empty"})

        # 1. Tampered pinned minase binary must stop training before renting or evaluating!
        pinned = loop_runner.directory / "bin/minase"
        good_bytes = pinned.read_bytes()
        pinned.write_bytes(good_bytes + b"\n# tampered\n")
        with (
            mock.patch.object(loop_runner, "_external_measurement", return_value=False),
            mock.patch("scripts.vast.zero.zero_vast.check_auth_and_list_instances", return_value=(True, [])),
        ):
            loop_runner.run()
        self.assertEqual(loop_runner.run_ledger.derive_state().run_status, "needs_investigation")
        self.assertIn("SHA-256", loop_runner.run_ledger.derive_state().status_reason)

        # Restore pinned binary and reset run status to ready; verify a training session that commits in its
        # detached worktree is rejected and its proposed branches are NOT registered!
        pinned.write_bytes(good_bytes)
        loop_runner.run_ledger.append({"event_type": "run_status", "status": "ready"})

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
            mock.patch.dict(os.environ, {"PATH": str(fake_bin) + os.pathsep + os.environ["PATH"]}),
            mock.patch.object(loop_runner, "_external_measurement", return_value=False),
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

    def test_vast_disabled_still_evaluates_trained_branches_and_needs_user_stops_before_ranking(self):
        shared = ledger.SharedLedger(self.root / "shared-disabled.jsonl")
        run_ledger = ledger.RunLedger(self.root / "run-disabled.jsonl")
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
        # Pre-populate two trained controls, one trained candidate b0001, and vast_rental_disabled (with 0 pending intents).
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
            can_rent=lambda: False,
        )
        summary = coord.run_all()
        self.assertEqual(summary.extended_branch_ids, ("b0001",))
        self.assertEqual(summary.branches["b0001"].verdict, "ranked")

        # Now verify that if a session sets run_status="needs_investigation" (e.g. outcome="needs_user"),
        # coordinator stops immediately and does NOT proceed to 400-pair ranking!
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
        self.assertNotIn(("b0001", 400), eval_calls2)
        self.assertEqual(run_ledger2.derive_state().run_status, "needs_investigation")

        # Also verify that an unresolved pending_vast_intents (e.g. rental returned destroyed=False on b0002)
        # immediately halts run_all() BEFORE starting 400-pair ranking of previously screened b0001!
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
        self.assertNotIn(("b0001", 400), eval_calls3)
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
                    .replace("replay_buffer_games = 1500000", "replay_buffer_games = 300")
                )
                self.assertIn("branch_from = 3", text)
                self.assertIn("cycles_per_branch = 2", text)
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
            self.assertTrue(archive_path.is_file())
            with tarfile.open(archive_path, "r") as tf:
                self.assertIn("scripts/loop/kinds/training.toml", tf.getnames())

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
            lr_ext = runner.LoopRunner.load(repo_root=repo, data_loop_dir=data_loop, name="r-src-ext")
            lr_ext.run_ledger.append({"event_type": "run_status", "status": "interrupted"})
            with self.assertRaises(ValueError):
                lr_ext.extend(add_vast_budget_usd=60.0)
        finally:
            os.environ["PATH"] = old_path


if __name__ == "__main__":
    unittest.main()
