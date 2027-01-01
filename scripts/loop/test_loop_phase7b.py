#!/usr/bin/env python3
"""Spec-first tests for Phase 7b: inference env setup and Colab/vast.ai dual-backend training."""

from dataclasses import replace
import hashlib
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest
from unittest import mock

REPO_ROOT = Path(__file__).resolve().parents[2]
if str(REPO_ROOT) not in sys.path:
    sys.path.insert(0, str(REPO_ROOT))

from scripts.colab import colab_ops
from scripts.loop import colab_rental, kinds, ledger, loop, retrospective, runner, test_loop_phase1, training, zero_eval
from scripts.vast.zero import zero_vast
from scripts.vast.zero.test_vast_zero import COMMIT, build_mini_alphazero_root, make_offer


def _create_fake_inference_env(root: Path) -> Path:
    """Create a minimal tools/train/zero/env.sh with dummy ORT library and 3 CUDA/TRT dirs."""
    zero_dir = root / "tools/train/zero"
    ort_lib = zero_dir / ".runtime/onnxruntime-linux-x64-gpu_cuda13-1.31.1/lib/libonnxruntime.so"
    ort_lib.parent.mkdir(parents=True, exist_ok=True)
    ort_lib.write_bytes(b"fake-ort-so")
    site = zero_dir / ".venv/lib/python3.13/site-packages"
    for rel in ("tensorrt_libs", "nvidia/cu13/lib", "nvidia/cudnn/lib"):
        (site / rel).mkdir(parents=True, exist_ok=True)
    env_sh = zero_dir / "env.sh"
    env_sh.write_text(
        "#!/usr/bin/env bash\n"
        'ZERO_DIR="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)"\n'
        'ORT_DIR="$ZERO_DIR/.runtime/onnxruntime-linux-x64-gpu_cuda13-1.31.1"\n'
        'ZERO_SITE_PACKAGES="$ZERO_DIR/.venv/lib/python3.13/site-packages"\n'
        'export RUSTUP_TOOLCHAIN="1.98.0"\n'
        'export CARGO_HOME="$ZERO_DIR/.runtime/cargo"\n'
        'export ORT_DYLIB_PATH="$ORT_DIR/lib/libonnxruntime.so"\n'
        'export LD_LIBRARY_PATH="$ZERO_SITE_PACKAGES/tensorrt_libs:$ZERO_SITE_PACKAGES/nvidia/cu13/lib:$ZERO_SITE_PACKAGES/nvidia/cudnn/lib${LD_LIBRARY_PATH:+:$LD_LIBRARY_PATH}"\n'
        'export PATH="$ZERO_DIR/.runtime/bin:$PATH"\n',
        encoding="utf-8",
    )
    return env_sh


class InferenceEnvTests(unittest.TestCase):
    def test_extract_validate_and_build_only_two_variables(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            env_sh = _create_fake_inference_env(root)
            extracted = zero_eval.extract_inference_env(env_sh)
            zero_eval.validate_inference_env(extracted)
            self.assertTrue(extracted["ort_dylib_path"].endswith("libonnxruntime.so"))
            self.assertEqual(len(extracted["required_ld_dirs"]), 3)

            base = {
                "PATH": "/usr/bin:/bin",
                "RUSTUP_TOOLCHAIN": "stable",
                "CARGO_HOME": "/home/user/.cargo",
                "LD_LIBRARY_PATH": "/existing/lib",
            }
            sub_env = zero_eval.build_inference_subprocess_env(base, extracted)
            self.assertEqual(sub_env["PATH"], "/usr/bin:/bin")
            self.assertEqual(sub_env["RUSTUP_TOOLCHAIN"], "stable")
            self.assertEqual(sub_env["CARGO_HOME"], "/home/user/.cargo")
            self.assertEqual(sub_env["ORT_DYLIB_PATH"], extracted["ort_dylib_path"])
            self.assertTrue(sub_env["LD_LIBRARY_PATH"].endswith(":/existing/lib"))
            for directory in extracted["required_ld_dirs"]:
                self.assertIn(directory, sub_env["LD_LIBRARY_PATH"].split(":"))

            # Verify actual subprocess receives only the two overlaid variables.
            probe = subprocess.run(
                [
                    sys.executable,
                    "-c",
                    "import json, os; print(json.dumps({k: os.environ.get(k) for k in "
                    "('ORT_DYLIB_PATH','LD_LIBRARY_PATH','PATH','RUSTUP_TOOLCHAIN','CARGO_HOME')}))",
                ],
                env=sub_env,
                capture_output=True,
                text=True,
                check=True,
            )
            observed = json.loads(probe.stdout)
            self.assertEqual(observed["ORT_DYLIB_PATH"], extracted["ort_dylib_path"])
            self.assertEqual(observed["PATH"], "/usr/bin:/bin")
            self.assertEqual(observed["RUSTUP_TOOLCHAIN"], "stable")

            # Missing ORT_DYLIB_PATH fails fast.
            Path(extracted["ort_dylib_path"]).unlink()
            with self.assertRaises(ValueError):
                zero_eval.validate_inference_env(extracted)

            # Restoring ORT_DYLIB_PATH and removing one LD dir fails fast.
            Path(extracted["ort_dylib_path"]).write_bytes(b"fake")
            Path(extracted["required_ld_dirs"][1]).rmdir()
            with self.assertRaises(ValueError):
                zero_eval.validate_inference_env(extracted)


class TrainingKindColabConfigTests(unittest.TestCase):
    def test_training_toml_loads_colab_profiles_and_rejects_invalid_profiles(self):
        definition = kinds.load_kind_file(REPO_ROOT / "scripts/loop/kinds/training.toml")
        profiles = definition.settings["colab_profiles"]
        self.assertEqual(set(profiles.keys()), {"G4", "A100", "L4"})
        for gpu in ("G4", "A100", "L4"):
            self.assertEqual(set(profiles[gpu].keys()), {"cycle_minutes", "max_cu_per_hour", "setup_minutes"})
        self.assertEqual(definition.settings["colab_max_sessions_per_branch"], 3)
        self.assertEqual(definition.settings["colab_session_limit_hours"], 8.0)
        self.assertEqual(definition.settings["colab_session_stop_margin_minutes"], 10.0)

        with tempfile.TemporaryDirectory() as tmp:
            raw = (REPO_ROOT / "scripts/loop/kinds/training.toml").read_text(encoding="utf-8")
            bad = Path(tmp) / "bad.toml"
            bad.write_text(raw.replace("max_cu_per_hour = 8.9", "max_cu_per_hour = 0.0"), encoding="utf-8")
            with self.assertRaises(kinds.KindConfigError):
                kinds.load_kind_file(bad)

            bad2 = Path(tmp) / "bad2.toml"
            bad2.write_text(raw + "\n[colab_profiles.T4]\ncycle_minutes = 60.0\nmax_cu_per_hour = 1.0\nsetup_minutes = 20.0\n", encoding="utf-8")
            with self.assertRaises(kinds.KindConfigError):
                kinds.load_kind_file(bad2)


class ColabBudgetAndDecisionUnitTests(unittest.TestCase):
    def test_branch_and_session_cu_estimation_accounts_for_multi_session_setup(self):
        g4 = {"cycle_minutes": 61.0, "max_cu_per_hour": 8.9, "setup_minutes": 20.0}
        # Work limit per session = 8h - 10m = 470m. Setup 20m -> 450m left -> floor(450/61)=7 cycles/session.
        # 10 cycles requires 2 sessions: (2*20 + 10*61) = 650 min -> 650/60 * 8.9 CU.
        sessions, branch_cu = colab_rental.estimate_colab_branch_cu(
            cycles_per_branch=10, profile=g4, session_limit_hours=8.0, stop_margin_minutes=10.0
        )
        self.assertEqual(sessions, 2)
        self.assertAlmostEqual(branch_cu, (2 * 20.0 + 10 * 61.0) / 60.0 * 8.9, places=6)

        # Single cycle fits in 1 session: (20 + 61) = 81 min.
        sessions_1, branch_cu_1 = colab_rental.estimate_colab_branch_cu(
            cycles_per_branch=1, profile=g4, session_limit_hours=8.0, stop_margin_minutes=10.0
        )
        self.assertEqual(sessions_1, 1)
        self.assertAlmostEqual(branch_cu_1, (20.0 + 61.0) / 60.0 * 8.9, places=6)

        # Session reservation caps at 8.0 hours (includes 10m stop margin).
        hours_10, res_cu_10 = colab_rental.estimate_colab_session_cu(
            remaining_cycles=10, profile=g4, session_limit_hours=8.0, stop_margin_minutes=10.0
        )
        self.assertAlmostEqual(hours_10, 8.0, places=6)
        self.assertAlmostEqual(res_cu_10, 8.0 * 8.9, places=6)

        # 1 cycle reservation = setup (20m) + 1 cycle (61m) + stop margin (10m) = 91m.
        hours_1, res_cu_1 = colab_rental.estimate_colab_session_cu(
            remaining_cycles=1, profile=g4, session_limit_hours=8.0, stop_margin_minutes=10.0
        )
        self.assertAlmostEqual(hours_1, 91.0 / 60.0, places=6)
        self.assertAlmostEqual(res_cu_1, 91.0 / 60.0 * 8.9, places=6)

    def test_validate_minimum_training_budget_combined_and_solo_boundaries(self):
        offer = make_offer(dph_total=0.5, storage_cost=0.1, inet_down_cost=0.001, inet_up_cost=0.001)
        est = zero_vast.TransferEstimate(upload_bytes_cap=1_000_000, download_bytes_cap=1_000_000)
        quote = zero_vast.compute_reservation(
            offer, estimated_branch_hours=3.0, disk_gb=100,
            upload_bytes_cap=est.upload_bytes_cap, download_bytes_cap=est.download_bytes_cap,
        )
        branch_cu = 100.0

        # Both zero -> ok.
        training.validate_minimum_training_budget(
            colab_budget_cu=0.0, colab_balance_cu=None, colab_branch_cu=None,
            vast_budget_usd=0.0, available_vast_usd=0.0, offers=[],
            estimated_branch_hours=3.0, disk_gb=100, transfer_estimate=None,
        )
        # Colab only: exact 3 branches passes; 2.99 branches fails.
        training.validate_minimum_training_budget(
            colab_budget_cu=300.0, colab_balance_cu=300.0, colab_branch_cu=branch_cu,
            vast_budget_usd=0.0, available_vast_usd=0.0, offers=[],
            estimated_branch_hours=3.0, disk_gb=100, transfer_estimate=None,
        )
        with self.assertRaises(ValueError):
            training.validate_minimum_training_budget(
                colab_budget_cu=299.99, colab_balance_cu=500.0, colab_branch_cu=branch_cu,
                vast_budget_usd=0.0, available_vast_usd=0.0, offers=[],
                estimated_branch_hours=3.0, disk_gb=100, transfer_estimate=None,
            )
        # Combined: 2 Colab + 1 Vast = 3 passes.
        training.validate_minimum_training_budget(
            colab_budget_cu=200.0, colab_balance_cu=250.0, colab_branch_cu=branch_cu,
            vast_budget_usd=quote.total_usd, available_vast_usd=quote.total_usd, offers=[offer],
            estimated_branch_hours=3.0, disk_gb=100, transfer_estimate=est,
        )
        # Combined: 1 Colab + 1 Vast = 2 fails.
        with self.assertRaises(ValueError):
            training.validate_minimum_training_budget(
                colab_budget_cu=150.0, colab_balance_cu=250.0, colab_branch_cu=branch_cu,
                vast_budget_usd=quote.total_usd, available_vast_usd=quote.total_usd, offers=[offer],
                estimated_branch_hours=3.0, disk_gb=100, transfer_estimate=est,
            )
        # Positive Colab budget below 1 branch fails even when Vast covers 3 branches.
        with self.assertRaises(ValueError):
            training.validate_minimum_training_budget(
                colab_budget_cu=99.99, colab_balance_cu=500.0, colab_branch_cu=branch_cu,
                vast_budget_usd=3 * quote.total_usd, available_vast_usd=3 * quote.total_usd, offers=[offer],
                estimated_branch_hours=3.0, disk_gb=100, transfer_estimate=est,
            )
        # Positive Vast budget below 1 branch fails even when Colab covers 3 branches.
        with self.assertRaises(ValueError):
            training.validate_minimum_training_budget(
                colab_budget_cu=300.0, colab_balance_cu=500.0, colab_branch_cu=branch_cu,
                vast_budget_usd=quote.total_usd - 0.01, available_vast_usd=quote.total_usd - 0.01, offers=[offer],
                estimated_branch_hours=3.0, disk_gb=100, transfer_estimate=est,
            )

    def test_decide_backend_failure_streaks_and_continuation_boundaries(self):
        # Colab preferred when available >= 1 full branch CU.
        self.assertEqual(
            colab_rental.decide_training_backend(
                colab_budget_cu=200.0, colab_available_cu=100.0, colab_balance_cu=120.0,
                colab_branch_cu=100.0, colab_disabled_reason=None,
                vast_budget_usd=50.0, vast_available_usd=50.0, vast_min_quote_usd=10.0,
                vast_disabled_reason=None, has_unresolved_colab=False,
            ),
            "colab",
        )
        # Switch to vast when Colab remaining < 1 full branch CU and no unresolved Colab intent.
        self.assertEqual(
            colab_rental.decide_training_backend(
                colab_budget_cu=200.0, colab_available_cu=99.0, colab_balance_cu=120.0,
                colab_branch_cu=100.0, colab_disabled_reason=None,
                vast_budget_usd=50.0, vast_available_usd=50.0, vast_min_quote_usd=10.0,
                vast_disabled_reason=None, has_unresolved_colab=False,
            ),
            "vast",
        )
        # Never switch to vast when unresolved Colab rental exists.
        self.assertIsNone(
            colab_rental.decide_training_backend(
                colab_budget_cu=200.0, colab_available_cu=0.0, colab_balance_cu=0.0,
                colab_branch_cu=100.0, colab_disabled_reason="stop unconfirmed",
                vast_budget_usd=50.0, vast_available_usd=50.0, vast_min_quote_usd=10.0,
                vast_disabled_reason=None, has_unresolved_colab=True,
            ),
        )
        # Same-day 3 consecutive allocation failures disables Colab; date change and success reset.
        failures, disabled = colab_rental.record_colab_allocation_failure({}, local_date="2026-12-24")
        self.assertFalse(disabled)
        failures, disabled = colab_rental.record_colab_allocation_failure(failures, local_date="2026-12-24")
        self.assertFalse(disabled)
        failures, disabled = colab_rental.record_colab_allocation_failure(failures, local_date="2026-12-24")
        self.assertTrue(disabled)
        failures, disabled = colab_rental.record_colab_allocation_failure(failures, local_date="2026-12-25")
        self.assertFalse(disabled)
        self.assertEqual(failures, {"2026-12-25": 1})

        # Continuation boundaries.
        ok, reason = colab_rental.should_continue_colab_branch(
            completed_cycles=5, target_cycles=10, sessions_used=1, max_sessions=3,
            cycles_completed_in_last_session=5, next_session_cu=50.0,
            available_colab_cu=60.0, actual_balance_cu=60.0,
            remaining_run_seconds=10 * 3600, min_session_seconds=3600,
        )
        self.assertTrue(ok)
        self.assertIsNone(reason)

        for kwargs, expected_word in (
            (dict(sessions_used=3), "session"),
            (dict(cycles_completed_in_last_session=0), "progress"),
            (dict(available_colab_cu=49.9), "CU"),
            (dict(actual_balance_cu=49.9), "balance"),
            (dict(remaining_run_seconds=1800), "deadline"),
        ):
            params = dict(
                completed_cycles=5, target_cycles=10, sessions_used=1, max_sessions=3,
                cycles_completed_in_last_session=5, next_session_cu=50.0,
                available_colab_cu=60.0, actual_balance_cu=60.0,
                remaining_run_seconds=10 * 3600, min_session_seconds=3600,
            ) | kwargs
            ok, reason = colab_rental.should_continue_colab_branch(**params)
            self.assertFalse(ok)
            self.assertIsNotNone(reason)

        self.assertAlmostEqual(
            colab_rental.compute_colab_actual_cu(rate_cu_per_hour=8.9, started_at=1000.0, stopped_at=4600.0),
            8.9,
            places=6,
        )


class ColabLedgerPersistenceTests(unittest.TestCase):
    def test_colab_reservation_settlement_idempotency_and_summary(self):
        with tempfile.TemporaryDirectory() as tmp:
            run_ledger = ledger.RunLedger(Path(tmp) / "ledger.jsonl")
            run_ledger.append(
                {
                    "event_type": "intent_colab_create",
                    "reservation_id": "r1:control-1:s1",
                    "branch_id": "control-1",
                    "session_name": "minase-loop-r1-control-1-s1",
                    "gpu": "G4",
                    "amount_cu": 71.2,
                }
            )
            run_ledger.reserve_colab_budget(
                reservation_id="r1:control-1:s1",
                amount_cu=71.2,
                run_budget_cu=200.0,
                branch_id="control-1",
                session_name="minase-loop-r1-control-1-s1",
                gpu="G4",
            )
            # Duplicate identical reservation is idempotent.
            run_ledger.reserve_colab_budget(
                reservation_id="r1:control-1:s1",
                amount_cu=71.2,
                run_budget_cu=200.0,
                branch_id="control-1",
                session_name="minase-loop-r1-control-1-s1",
                gpu="G4",
            )
            summary = run_ledger.colab_budget_summary(200.0)
            self.assertAlmostEqual(summary["spent_cu"], 0.0)
            self.assertAlmostEqual(summary["reserved_cu"], 71.2)
            self.assertAlmostEqual(summary["available_cu"], 128.8)

            # Settle and verify idempotent re-settlement does not double-count.
            run_ledger.settle_colab_budget(
                reservation_id="r1:control-1:s1",
                actual_cu=12.5,
                balance_diff_cu=12.4,
            )
            run_ledger.settle_colab_budget(
                reservation_id="r1:control-1:s1",
                actual_cu=12.5,
                balance_diff_cu=12.4,
            )
            run_ledger.append({"event_type": "colab_reconciled", "reservation_id": "r1:control-1:s1"})
            reloaded = ledger.RunLedger(Path(tmp) / "ledger.jsonl")
            summary2 = reloaded.colab_budget_summary(200.0)
            self.assertAlmostEqual(summary2["spent_cu"], 12.5)
            self.assertAlmostEqual(summary2["reserved_cu"], 0.0)
            self.assertAlmostEqual(summary2["available_cu"], 187.5)
            self.assertEqual(reloaded.derive_state().pending_colab_intents, {})

            # Conflicting settlement raises LedgerError.
            with self.assertRaises(ledger.LedgerError):
                reloaded.settle_colab_budget(reservation_id="r1:control-1:s1", actual_cu=15.0)

            # Re-reserving a settled reservation_id must be rejected.
            with self.assertRaises(ledger.LedgerError):
                reloaded.reserve_colab_budget(
                    reservation_id="r1:control-1:s1",
                    amount_cu=71.2,
                    run_budget_cu=200.0,
                    branch_id="control-1",
                    session_name="minase-loop-r1-control-1-s1",
                    gpu="G4",
                )
            self.assertEqual(reloaded.next_colab_attempt_index("r1", "control-1"), 2)


class Phase7bIntegrationRepresentativeTests(unittest.TestCase):
    def setUp(self):
        self._tmp = tempfile.TemporaryDirectory(prefix="minase-p7b-")
        self.addCleanup(self._tmp.cleanup)
        self.root = Path(self._tmp.name)

    def _base_start_argv(self, repo: Path, data_loop: Path, meta: dict, name: str) -> list[str]:
        return [
            "start",
            "--name", name,
            "--deadline", "2099-01-01T00:00:00+00:00",
            "--workstation-budget-hours", "40",
            "--kind-limit", "training=20",
            "--bench-cpu", "2",
            "--external-rl3-spent-usd", "0",
            "--session-budget-usd", "10",
            "--eval-file", meta["eval_file"],
            "--hachu-bin", meta["hachu_bin"],
            "--repo-root", str(repo),
            "--data-loop-dir", str(data_loop),
            "--clock-python", meta["clock_python"],
            "--sysfs-cpus-path", meta["sysfs_cpus"],
        ]

    def test_cli_validation_solo_backends_and_extend_restrictions(self):
        ws = self.root / "ws"
        ws.mkdir()
        helper = test_loop_phase1.RunnerIntegrationFakeCommandTests()
        repo, _, data_loop, meta = helper._setup_fake_env(ws)
        for toml_file in (REPO_ROOT / "scripts/loop/kinds").glob("*.toml"):
            (repo / "scripts/loop/kinds" / toml_file.name).write_text(
                toml_file.read_text(encoding="utf-8"), encoding="utf-8"
            )
        test_loop_phase1._git(repo, "add", "scripts/loop/kinds")
        test_loop_phase1._git(repo, "commit", "-m", "chore: add all loop kinds for phase 7b test")
        _create_fake_inference_env(repo)
        az, _ = build_mini_alphazero_root(ws / "az")
        fake_bin = Path(meta["bin_dir"])
        old_path = os.environ["PATH"]
        os.environ["PATH"] = str(fake_bin) + os.pathsep + old_path
        try:
            # 1. Both budgets 0 succeeds without colab or vast calls.
            with (
                mock.patch("scripts.colab.colab_ops.check_cli_version", side_effect=AssertionError("must not query colab")),
                mock.patch("scripts.vast.zero.rental.list_offers", side_effect=AssertionError("must not query vast")),
            ):
                rc = loop.main(
                    self._base_start_argv(repo, data_loop, meta, "both-zero")
                    + ["--colab-budget-cu", "0", "--vast-budget-usd", "0"]
                )
            self.assertEqual(rc, 0)

            # Extending a zero-training run with vast or colab budget is rejected.
            lr0 = runner.LoopRunner.load(repo_root=repo, data_loop_dir=data_loop, name="both-zero")
            lr0.run_ledger.append({"event_type": "run_status", "status": "interrupted"})
            with self.assertRaises(ValueError):
                lr0.extend(add_vast_budget_usd=60.0)
            with self.assertRaises(ValueError):
                lr0.extend(add_colab_budget_cu=300.0)

            # 2. --colab-budget-cu 0 with --colab-gpu G4 must fail.
            rc_bad_gpu = loop.main(
                self._base_start_argv(repo, data_loop, meta, "bad-gpu")
                + ["--colab-budget-cu", "0", "--colab-gpu", "G4", "--vast-budget-usd", "0"]
            )
            self.assertEqual(rc_bad_gpu, 1)

            # 3. --colab-budget-cu > 0 without --colab-gpu must fail.
            rc_missing_gpu = loop.main(
                self._base_start_argv(repo, data_loop, meta, "missing-gpu")
                + ["--colab-budget-cu", "400", "--vast-budget-usd", "0",
                   "--notify-cmd", "/bin/true", "--alphazero-root", str(az)]
            )
            self.assertEqual(rc_missing_gpu, 1)

            # 4. Colab-only start succeeds without vast CLI or vast offer lookup; records inference_env.
            (fake_bin / "colab").write_text("#!/bin/sh\necho Version: 0.7.5\n", encoding="utf-8")
            (fake_bin / "colab").chmod(0o755)
            snap = colab_ops.ColabStateSnapshot(
                account_email="user@example.com",
                consumption=colab_ops.ColabConsumption(500.0, 0.0, 0),
                assignments=(),
            )
            with (
                mock.patch("scripts.colab.colab_ops.check_cli_version", return_value="0.7.5"),
                mock.patch("scripts.colab.colab_ops.query_state", return_value=snap),
                mock.patch("scripts.vast.zero.zero_vast.verify_parent_reference", return_value={"last_cycle": 100, "files": {}}),
                mock.patch("scripts.vast.zero.rental.list_offers", side_effect=AssertionError("must not query vast")),
            ):
                rc_colab = loop.main(
                    self._base_start_argv(repo, data_loop, meta, "colab-only")
                    + ["--colab-budget-cu", "400", "--colab-gpu", "G4", "--vast-budget-usd", "0",
                       "--notify-cmd", "/bin/true", "--alphazero-root", str(az)]
                )
            self.assertEqual(rc_colab, 0)
            lr_c = runner.LoopRunner.load(repo_root=repo, data_loop_dir=data_loop, name="colab-only")
            self.assertIn("inference_env", lr_c.config)
            st = lr_c.status()
            self.assertAlmostEqual(st["remaining_colab_cu"], 400.0)
            self.assertAlmostEqual(st["colab_spent_cu"], 0.0)
            self.assertAlmostEqual(st["colab_reserved_cu"], 0.0)

            # 5. Vast-only start succeeds without colab CLI, and refuses extend(add_colab_budget_cu > 0).
            (fake_bin / "colab").unlink()
            offer = make_offer(dph_total=0.5, storage_cost=0.1, inet_down_cost=0.001, inet_up_cost=0.001)
            with (
                mock.patch("scripts.colab.colab_ops.check_cli_version", side_effect=AssertionError("must not query colab")),
                mock.patch("scripts.vast.zero.zero_vast.verify_parent_reference", return_value={"last_cycle": 100, "files": {}}),
                mock.patch("scripts.vast.zero.zero_vast.estimate_transfer_bytes",
                           return_value=zero_vast.TransferEstimate(1_000_000, 1_000_000)),
                mock.patch("scripts.vast.zero.rental.list_offers", return_value=[offer]),
            ):
                rc_vast = loop.main(
                    self._base_start_argv(repo, data_loop, meta, "vast-only")
                    + ["--colab-budget-cu", "0", "--vast-budget-usd", "60",
                       "--notify-cmd", "/bin/true", "--alphazero-root", str(az)]
                )
            self.assertEqual(rc_vast, 0)
            lr_v = runner.LoopRunner.load(repo_root=repo, data_loop_dir=data_loop, name="vast-only")
            lr_v.run_ledger.append({"event_type": "run_status", "status": "interrupted"})
            with self.assertRaises(ValueError):
                lr_v.extend(add_colab_budget_cu=100.0)
        finally:
            os.environ["PATH"] = old_path

    def test_colab_stop_unconfirmed_holds_needs_investigation_and_never_switches_to_vast(self):
        run_ledger = ledger.RunLedger(self.root / "run-unconfirmed.jsonl")
        shared = ledger.SharedLedger(self.root / "shared-unconfirmed.jsonl")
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
        az, _ = build_mini_alphazero_root(self.root / "az-unconfirmed")
        vast_called = []

        def fake_colab_rent(branch):
            return training.BranchRunResult(
                completed_cycles=0,
                all_cycles_complete=False,
                final_network_path=None,
                actual_cost=None,
                cleaned_up=False,
                held_reason="Colab stop unconfirmed",
                backend="colab",
                gpu="G4",
                needs_investigation=True,
            )

        coord = training.TrainingBranchCoordinator(
            run_name="r-unc",
            alphazero_root=az,
            commit=COMMIT,
            kind=training_kind,
            run_ledger=run_ledger,
            shared_ledger=shared,
            run_vast_budget_usd=60.0,
            external_rl3_spent_usd=0.0,
            offers_fn=lambda: vast_called.append("offers") or [],
            session_fn=lambda: [],
            rent_fn=lambda branch: vast_called.append("vast_rent"),
            eval_fn=lambda branch, seed, pairs: None,
            run_colab_budget_cu=300.0,
            colab_gpu="G4",
            colab_balance_fn=lambda: 500.0,
            colab_rent_fn=fake_colab_rent,
        )
        coord.run_all()
        self.assertEqual(vast_called, [])
        state = run_ledger.derive_state()
        self.assertEqual(state.training_branches["control-1"].verdict, "held")
        self.assertEqual(state.run_status, "needs_investigation")

    def test_colab_switch_to_vast_on_exhausted_cu_and_retrospective_lists_cu_and_backend(self):
        run_ledger = ledger.RunLedger(self.root / "run-switch.jsonl")
        shared = ledger.SharedLedger(self.root / "shared-switch.jsonl")
        training_kind = kinds.load_kind_file(REPO_ROOT / "scripts/loop/kinds/training.toml")
        training_kind = replace(
            training_kind,
            settings={
                **training_kind.settings,
                "branch_from": 3,
                "cycles_per_branch": 1,
                "control_settings": {**training_kind.settings["control_settings"], "replay_buffer_games": 300},
            },
        )
        az, parent_run = build_mini_alphazero_root(self.root / "az-switch")
        zero_vast.prepare_parent_reference(
            alphazero_root=az, source_series="cycles-rl2-az", parent_run_dir=parent_run,
            target_base_dir="cycles-loop-rl3-base-v4", last_cycle=3,
        )
        offer = make_offer(dph_total=0.5, storage_cost=0.1, inet_down_cost=0.001, inet_up_cost=0.001)
        backends_used = []

        def fake_colab_rent(branch):
            backends_used.append((branch.branch_id, "colab"))
            # Reserve and settle 15 CU so remaining CU drops below 1 branch (~12 CU for 1 cycle G4).
            run_ledger.reserve_colab_budget(
                reservation_id=f"r-sw:{branch.branch_id}:s1",
                amount_cu=14.0,
                run_budget_cu=15.0,
                branch_id=branch.branch_id,
                session_name=f"minase-loop-r-sw-{branch.branch_id}-s1",
                gpu="G4",
            )
            run_ledger.settle_colab_budget(reservation_id=f"r-sw:{branch.branch_id}:s1", actual_cu=10.0)
            net = self.root / f"{branch.branch_id}.onnx"
            net.write_bytes(b"onnx")
            return training.BranchRunResult(
                completed_cycles=1,
                all_cycles_complete=True,
                final_network_path=str(net),
                actual_cost=10.0,
                cleaned_up=True,
                held_reason=None,
                backend="colab",
                gpu="G4",
            )

        def fake_vast_rent(branch):
            backends_used.append((branch.branch_id, "vast"))
            net = self.root / f"{branch.branch_id}.onnx"
            net.write_bytes(b"onnx")
            return training.VastBranchRunResult(
                completed_cycles=1,
                all_cycles_complete=True,
                final_network_path=str(net),
                actual_cost_usd=1.25,
                destroyed=True,
                held_reason=None,
            )

        def fake_eval(branch, seed, pairs):
            pair_scores = tuple(
                zero_eval.PairScore(i, {"seed": seed + i, "moves": []}, 1.0 if i <= 20 else 0.0)
                for i in range(1, pairs + 1)
            )
            return zero_eval.FixedEvalSummary(pair_scores, pairs, pairs, 0, 0, 0.20, False, None)

        coord = training.TrainingBranchCoordinator(
            run_name="r-sw",
            alphazero_root=az,
            commit=COMMIT,
            kind=training_kind,
            run_ledger=run_ledger,
            shared_ledger=shared,
            run_vast_budget_usd=60.0,
            external_rl3_spent_usd=0.0,
            offers_fn=lambda: [offer],
            session_fn=lambda: [],
            rent_fn=fake_vast_rent,
            eval_fn=fake_eval,
            run_colab_budget_cu=15.0,
            colab_gpu="G4",
            colab_balance_fn=lambda: 500.0,
            colab_rent_fn=fake_colab_rent,
        )
        coord.run_all()
        self.assertEqual(backends_used, [("control-1", "colab"), ("control-2", "vast")])

        state = run_ledger.derive_state()
        md = retrospective.render_retrospective_markdown(
            name="r-sw",
            config={
                "start_commit": COMMIT,
                "workstation_budget_hours": 10.0,
                "session_budget_usd": 10.0,
                "vast_budget_usd": 60.0,
                "colab_budget_cu": 15.0,
                "colab_gpu": "G4",
            },
            head=COMMIT,
            state=state,
            events=run_ledger.read_events(),
            kind_defs={"training": training_kind},
            checks=[],
            via_finish=False,
            vast_spent=1.25,
            vast_checked=True,
            colab_spent=10.0,
            colab_reserved=0.0,
            colab_checked=True,
        )
        self.assertIn("10.00 CU", md)
        self.assertIn("colab", md)
        self.assertIn("G4", md)
        self.assertIn("vast", md)

    def test_run_colab_branch_multi_session_continuation_and_startup_recovery(self):
        az, _ = build_mini_alphazero_root(self.root / "az-multi")
        training_kind = kinds.load_kind_file(REPO_ROOT / "scripts/loop/kinds/training.toml")
        settings = {
            **training_kind.settings,
            "branch_from": 3,
            "cycles_per_branch": 2,
            "control_settings": {**training_kind.settings["control_settings"], "replay_buffer_games": 300},
        }
        run_ledger = ledger.RunLedger(self.root / "run-multi.jsonl")
        branch = ledger.TrainingBranch(
            branch_id="control-1",
            settings=settings["control_settings"],
            generation_seed_offset=10_000_000,
            train_seed_base=1_000_000,
        )
        run_ledger.append({"event_type": "training_branch_registered", **vars(branch)})

        created_sessions = []
        cycles_invoked = []
        unassigned = []
        active_endpoints = set()

        def fake_query():
            assignments = tuple(
                colab_ops.ColabAssignment(ep, "G4", "GPU", "STANDARD")
                for ep in sorted(active_endpoints)
            )
            return colab_ops.ColabStateSnapshot(
                account_email="user@example.com",
                consumption=colab_ops.ColabConsumption(500.0, 8.9 if active_endpoints else 0.0, len(assignments)),
                assignments=assignments,
            )

        def fake_create(*, config_path, session_name, gpu, **_kwargs):
            idx = len(created_sessions) + 1
            ep = f"m-s-ep{idx}"
            created_sessions.append((session_name, gpu, ep))
            config_path.parent.mkdir(parents=True, exist_ok=True)
            config_path.write_text(json.dumps({session_name: {"endpoint": ep}}), encoding="utf-8")
            active_endpoints.add(ep)
            return ep

        def fake_unassign(*, endpoint, expected_account_email, **_kwargs):
            self.assertEqual(expected_account_email, "user@example.com")
            active_endpoints.discard(endpoint)
            unassigned.append(endpoint)
            return fake_query()

        def fake_run_cycle(*, cycle, label, session_index, **_kwargs):
            cycles_invoked.append((session_index, cycle))
            # Session 1 completes cycle 4 then hits session deadline before cycle 5; Session 2 completes cycle 5.
            if session_index == 1 and cycle == 5:
                return False, "deadline"
            out = az / label / f"cycle-{cycle:04d}"
            for rel, body in (
                ("train/model.onnx", b"onnx-model"),
                ("train/checkpoint.pt", b"ckpt"),
                ("train/summary.json", b"{}"),
                ("check/pytorch.json", b"{}"),
                ("selfplay/summary.json", json.dumps({"games": 100, "chunks": 1, "training_files": ["chunk-00000.mnsd"]}).encode()),
                ("selfplay/chunk-00000.mnsd", b"mnsd"),
            ):
                p = out / rel
                p.parent.mkdir(parents=True, exist_ok=True)
                p.write_bytes(body)
            ledger_file = az / f"{label}.jsonl"
            with ledger_file.open("a", encoding="utf-8") as fh:
                fh.write(json.dumps({"cycle": cycle, "machine": {"kind": "colab"}}) + "\n")
            return True, None

        with (
            mock.patch("scripts.colab.colab_ops.check_cli_version", return_value="0.7.5"),
            mock.patch("scripts.colab.colab_ops.query_state", side_effect=fake_query),
            mock.patch("scripts.colab.colab_ops.create_session", side_effect=fake_create),
            mock.patch("scripts.colab.colab_ops.unassign_and_verify", side_effect=fake_unassign),
            mock.patch("scripts.vast.zero.zero_vast.verify_parent_reference", return_value={"last_cycle": 3, "files": {}}),
            mock.patch("scripts.vast.zero.zero_vast.ensure_source_archive", return_value=az / "src" / f"minase-{COMMIT}.tar"),
        ):
            result = colab_rental.run_colab_branch(
                repo=REPO_ROOT,
                root=az,
                directory=self.root / "training/control-1",
                run_name="r-multi",
                commit=COMMIT,
                kind=settings,
                branch=branch,
                gpu="G4",
                run_ledger=run_ledger,
                run_colab_budget_cu=300.0,
                harness=Path("/bin/true"),
                record=lambda info: run_ledger.append(
                    {"event_type": "training_branch_updated", "branch_id": branch.branch_id, "rental": info}
                ),
                notify=lambda msg: None,
                run_deadline=2_000_000_000.0,
                may_continue=lambda: True,
                prepare_session_fn=lambda **_kw: ("NVIDIA RTX PRO 6000 Blackwell Server Edition", "97887 MiB"),
                run_cycle_fn=fake_run_cycle,
                salvage_fn=lambda **_kw: None,
            )

        self.assertTrue(result.all_cycles_complete)
        self.assertEqual(result.completed_cycles, 2)
        self.assertTrue(result.cleaned_up)
        self.assertEqual(len(created_sessions), 2)
        self.assertEqual(unassigned, ["m-s-ep1", "m-s-ep2"])
        self.assertEqual(cycles_invoked, [(1, 4), (1, 5), (2, 5)])
        self.assertEqual(run_ledger.derive_state().pending_colab_intents, {})
        self.assertEqual(run_ledger.colab_budget_summary(300.0)["reserved_cu"], 0.0)

        # Startup recovery cleans up an abandoned endpoint recorded in ledger.
        rec_ledger = ledger.RunLedger(self.root / "run-recover.jsonl")
        rec_ledger.append(
            {
                "event_type": "intent_colab_create",
                "reservation_id": "r-rec:control-1:s1",
                "branch_id": "control-1",
                "session_name": "minase-loop-r-rec-control-1-s1",
                "gpu": "G4",
                "amount_cu": 20.0,
                "account_email": "user@example.com",
                "endpoint": "m-s-leftover",
                "rate_cu_per_hour": 8.9,
                "started_at": 1000.0,
            }
        )
        rec_ledger.reserve_colab_budget(
            reservation_id="r-rec:control-1:s1",
            amount_cu=20.0,
            run_budget_cu=100.0,
            branch_id="control-1",
            session_name="minase-loop-r-rec-control-1-s1",
            gpu="G4",
            endpoint="m-s-leftover",
            account_email="user@example.com",
            rate_cu_per_hour=8.9,
            started_at=1000.0,
        )
        leftover_active = {"m-s-leftover"}
        recovered_unassigned = []

        def rec_query():
            return colab_ops.ColabStateSnapshot(
                account_email="user@example.com",
                consumption=colab_ops.ColabConsumption(400.0, 8.9 if leftover_active else 0.0, len(leftover_active)),
                assignments=tuple(
                    colab_ops.ColabAssignment(ep, "G4", "GPU", "STANDARD") for ep in sorted(leftover_active)
                ),
            )

        def rec_unassign(*, endpoint, expected_account_email, **_kwargs):
            leftover_active.discard(endpoint)
            recovered_unassigned.append(endpoint)
            return rec_query()

        with (
            mock.patch("scripts.colab.colab_ops.query_state", side_effect=rec_query),
            mock.patch("scripts.colab.colab_ops.unassign_and_verify", side_effect=rec_unassign),
            mock.patch("time.time", return_value=4600.0),
        ):
            ok = colab_rental.recover_colab_sessions(
                run_name="r-rec",
                run_ledger=rec_ledger,
                notify=lambda msg: None,
                salvage_fn=lambda **_kw: None,
            )
        self.assertTrue(ok)
        self.assertEqual(recovered_unassigned, ["m-s-leftover"])
        self.assertEqual(rec_ledger.derive_state().pending_colab_intents, {})
        self.assertAlmostEqual(rec_ledger.colab_budget_summary(100.0)["spent_cu"], 8.9, places=4)

    def test_colab_gpu_mismatch_retries_without_consuming_learning_session_and_first_cycle_cu_overrun_holds(self):
        az, _ = build_mini_alphazero_root(self.root / "az-mismatch")
        training_kind = kinds.load_kind_file(REPO_ROOT / "scripts/loop/kinds/training.toml")
        settings = {
            **training_kind.settings,
            "branch_from": 3,
            "cycles_per_branch": 3,
            "control_settings": {**training_kind.settings["control_settings"], "replay_buffer_games": 300},
        }
        run_ledger = ledger.RunLedger(self.root / "run-mismatch.jsonl")
        branch = ledger.TrainingBranch(
            branch_id="b0001",
            settings=settings["control_settings"],
            generation_seed_offset=20_000_000,
            train_seed_base=2_000_000,
        )
        run_ledger.append({"event_type": "training_branch_registered", **vars(branch)})

        active = set()
        created = []
        unassigned = []
        now = [1000.0]

        def fake_query():
            return colab_ops.ColabStateSnapshot(
                account_email="user@example.com",
                consumption=colab_ops.ColabConsumption(500.0, 8.9 if active else 0.0, len(active)),
                assignments=tuple(colab_ops.ColabAssignment(ep, "G4", "GPU", "STANDARD") for ep in sorted(active)),
            )

        def fake_create(*, config_path, session_name, gpu, **_kw):
            ep = f"m-s-mm{len(created) + 1}"
            created.append(session_name)
            config_path.parent.mkdir(parents=True, exist_ok=True)
            config_path.write_text(json.dumps({session_name: {"endpoint": ep}}), encoding="utf-8")
            active.add(ep)
            return ep

        def fake_unassign(*, endpoint, expected_account_email, **_kw):
            active.discard(endpoint)
            unassigned.append(endpoint)
            return fake_query()

        prep_calls = [0]

        def prepare_mismatch_then_ok(**_kw):
            prep_calls[0] += 1
            if prep_calls[0] <= 2:
                now[0] += 60.0
                raise colab_ops.ColabGpuMismatchError("wrong GPU: NVIDIA L4")
            # Advance clock so setup takes 10 minutes, then cycle 1 takes 200 minutes -> projects well above branch estimate!
            now[0] += 600.0
            return ("NVIDIA RTX PRO 6000 Blackwell Server Edition", "97887 MiB")

        cycles_run = []

        def slow_cycle(*, cycle, label, **_kw):
            cycles_run.append(cycle)
            now[0] += 200 * 60.0
            out = az / label / f"cycle-{cycle:04d}"
            for rel, body in (
                ("train/model.onnx", b"onnx-model"),
                ("train/checkpoint.pt", b"ckpt"),
                ("train/summary.json", b"{}"),
                ("check/pytorch.json", b"{}"),
                ("selfplay/summary.json", json.dumps({"games": 100, "chunks": 1, "training_files": ["chunk-00000.mnsd"]}).encode()),
                ("selfplay/chunk-00000.mnsd", b"mnsd"),
            ):
                p = out / rel
                p.parent.mkdir(parents=True, exist_ok=True)
                p.write_bytes(body)
            with (az / f"{label}.jsonl").open("a", encoding="utf-8") as fh:
                fh.write(json.dumps({"cycle": cycle, "machine": {"kind": "colab"}}) + "\n")
            return True, None

        with (
            mock.patch("scripts.colab.colab_ops.check_cli_version", return_value="0.7.5"),
            mock.patch("scripts.colab.colab_ops.query_state", side_effect=fake_query),
            mock.patch("scripts.colab.colab_ops.create_session", side_effect=fake_create),
            mock.patch("scripts.colab.colab_ops.unassign_and_verify", side_effect=fake_unassign),
            mock.patch("scripts.vast.zero.zero_vast.verify_parent_reference", return_value={"last_cycle": 3, "files": {}}),
            mock.patch("scripts.vast.zero.zero_vast.ensure_source_archive", return_value=az / "src" / f"minase-{COMMIT}.tar"),
            mock.patch("scripts.loop.colab_rental.time.time", side_effect=lambda: now[0]),
        ):
            res = colab_rental.run_colab_branch(
                repo=REPO_ROOT,
                root=az,
                directory=self.root / "training/b0001",
                run_name="r-mm",
                commit=COMMIT,
                kind=settings,
                branch=branch,
                gpu="G4",
                run_ledger=run_ledger,
                run_colab_budget_cu=300.0,
                harness=Path("/bin/true"),
                record=lambda info: None,
                notify=lambda msg: None,
                run_deadline=now[0] + 100_000.0,
                may_continue=lambda: True,
                prepare_session_fn=prepare_mismatch_then_ok,
                run_cycle_fn=slow_cycle,
                salvage_fn=lambda **_kw: None,
            )

        # Two GPU mismatches retried and unassigned; 3rd succeeded and stopped after 1st cycle due to CU overrun.
        self.assertEqual(len(created), 3)
        self.assertEqual(unassigned, ["m-s-mm1", "m-s-mm2", "m-s-mm3"])
        self.assertEqual(cycles_run, [4])
        self.assertEqual(res.completed_cycles, 1)
        self.assertFalse(res.all_cycles_complete)
        self.assertTrue(res.cleaned_up)
        self.assertIn("first-cycle", res.held_reason)
        self.assertEqual(run_ledger.derive_state().pending_colab_intents, {})

    def test_ssh_control_path_matches_minase_zero_and_wait_ssh_retries_255(self):
        # Verify colab_rental._ssh and minase_zero Remote.connect share the exact same ControlPath.
        cfg = Path("/tmp/s1.json")
        session_name = "minase-loop-demo-control-1-s1"
        rental_ssh = colab_rental._ssh(cfg, session_name)
        expected_ctrl = f"ControlPath={colab_ops.control_socket_path(session_name)}"
        self.assertIn(expected_ctrl, rental_ssh)
        self.assertIn(f"ProxyCommand={colab_ops.build_ssh_proxy_command(cfg)}", rental_ssh)

        # Verify _wait_ssh retries exit code 255 and succeeds on 3rd attempt.
        attempts = []

        def fake_ssh_run(argv, **kwargs):
            attempts.append(argv)
            rc = 255 if len(attempts) < 3 else 0
            return subprocess.CompletedProcess(argv, rc, "", "Connection refused" if rc else "")

        with (
            mock.patch("scripts.loop.colab_rental.subprocess.run", side_effect=fake_ssh_run),
            mock.patch("scripts.loop.colab_rental.time.sleep"),
        ):
            colab_rental._wait_ssh(cfg, session_name, 2_000_000_000.0)
        self.assertEqual(len(attempts), 3)
        self.assertIn(expected_ctrl, attempts[0])

        # Verify _run_cycle invokes uv with --no-sync and cwd=repo/tools/train/zero so minase_zero imports.
        training_kind = kinds.load_kind_file(REPO_ROOT / "scripts/loop/kinds/training.toml")
        branch = ledger.TrainingBranch(
            branch_id="control-1",
            settings=training_kind.settings["control_settings"],
            generation_seed_offset=1_000_000,
            train_seed_base=1_000_000,
        )
        captured = {}

        def fake_cycle_run(argv, **kwargs):
            captured["argv"] = argv
            captured["cwd"] = kwargs["cwd"]
            return subprocess.CompletedProcess(argv, 0, "", "")

        cycle_dir = self.root / "cycle-cmd"
        cycle_dir.mkdir()
        with mock.patch("scripts.loop.colab_rental.subprocess.run", side_effect=fake_cycle_run):
            ok, reason = colab_rental._run_cycle(
                repo=REPO_ROOT, root=self.root, directory=cycle_dir, config_path=cfg,
                session_name=session_name, label="minase-loop-demo-control-1", cycle=101,
                kind=training_kind.settings, branch=branch, harness=Path("/bin/true"),
                commit=COMMIT, deadline=2_000_000_000.0,
                profile=training_kind.settings["colab_profiles"]["G4"],
            )
        self.assertFalse(ok)
        self.assertEqual(captured["cwd"], REPO_ROOT / "tools/train/zero")
        self.assertIn("--no-sync", captured["argv"])
        self.assertIn("--colab-config", captured["argv"])

    def test_single_cycle_deadline_bounded_by_reserved_hours_and_skips_first_cycle_overrun(self):
        az, _ = build_mini_alphazero_root(self.root / "az-1c")
        training_kind = kinds.load_kind_file(REPO_ROOT / "scripts/loop/kinds/training.toml")
        settings = {
            **training_kind.settings,
            "branch_from": 3,
            "cycles_per_branch": 1,
            "control_settings": {**training_kind.settings["control_settings"], "replay_buffer_games": 300},
        }
        run_ledger = ledger.RunLedger(self.root / "run-1c.jsonl")
        branch = ledger.TrainingBranch(
            branch_id="control-1",
            settings=settings["control_settings"],
            generation_seed_offset=30_000_000,
            train_seed_base=3_000_000,
        )
        run_ledger.append({"event_type": "training_branch_registered", **vars(branch)})
        # Pre-seed a settled s1 reservation so next session must use s2!
        run_ledger.reserve_colab_budget(
            reservation_id="r-1c:control-1:s1",
            amount_cu=5.0,
            run_budget_cu=300.0,
            branch_id="control-1",
            session_name="minase-loop-r-1c-control-1-s1",
            gpu="G4",
        )
        run_ledger.settle_colab_budget(reservation_id="r-1c:control-1:s1", actual_cu=0.0)

        active = set()
        now = [10000.0]
        seen = {}
        balance = [500.0]

        def fake_query():
            return colab_ops.ColabStateSnapshot(
                account_email="pinned@example.com",
                consumption=colab_ops.ColabConsumption(balance[0], 8.9 if active else 0.0, len(active)),
                assignments=tuple(colab_ops.ColabAssignment(ep, "G4", "GPU", "STANDARD") for ep in sorted(active)),
            )

        def fake_create(*, config_path, session_name, gpu, **_kw):
            seen["session_name"] = session_name
            ep = "m-s-1c"
            config_path.parent.mkdir(parents=True, exist_ok=True)
            config_path.write_text(json.dumps({session_name: {"endpoint": ep}}), encoding="utf-8")
            active.add(ep)
            return ep

        def fake_unassign(*, endpoint, expected_account_email, **_kw):
            active.discard(endpoint)
            # Simulate monthly CU grant increasing balance so balance_diff_cu is negative.
            balance[0] = 600.0
            return fake_query()

        def fake_prepare(*, deadline, salvage_deadline, **_kw):
            seen["work_deadline"] = deadline
            seen["salvage_deadline"] = salvage_deadline
            now[0] += 25 * 60.0
            return ("NVIDIA RTX PRO 6000 Blackwell Server Edition", "97887 MiB")

        def fake_cycle(*, cycle, label, **_kw):
            # Exceed 81 min slightly (25m setup + 65m cycle = 90m), but completed == target (1) must NOT hold!
            now[0] += 65 * 60.0
            out = az / label / f"cycle-{cycle:04d}"
            for rel, body in (
                ("train/model.onnx", b"onnx-model"),
                ("train/checkpoint.pt", b"ckpt"),
                ("train/summary.json", b"{}"),
                ("check/pytorch.json", b"{}"),
                ("selfplay/summary.json", json.dumps({"games": 100, "chunks": 1, "training_files": ["chunk-00000.mnsd"]}).encode()),
                ("selfplay/chunk-00000.mnsd", b"mnsd"),
            ):
                p = out / rel
                p.parent.mkdir(parents=True, exist_ok=True)
                p.write_bytes(body)
            with (az / f"{label}.jsonl").open("a", encoding="utf-8") as fh:
                fh.write(json.dumps({"cycle": cycle, "machine": {"kind": "colab"}}) + "\n")
            return True, None

        with (
            mock.patch("scripts.colab.colab_ops.check_cli_version", return_value="0.7.5"),
            mock.patch("scripts.colab.colab_ops.query_state", side_effect=fake_query),
            mock.patch("scripts.colab.colab_ops.create_session", side_effect=fake_create),
            mock.patch("scripts.colab.colab_ops.unassign_and_verify", side_effect=fake_unassign),
            mock.patch("scripts.vast.zero.zero_vast.verify_parent_reference", return_value={"last_cycle": 3, "files": {}}),
            mock.patch("scripts.vast.zero.zero_vast.ensure_source_archive", return_value=az / "src" / f"minase-{COMMIT}.tar"),
            mock.patch("scripts.loop.colab_rental.time.time", side_effect=lambda: now[0]),
        ):
            res = colab_rental.run_colab_branch(
                repo=REPO_ROOT,
                root=az,
                directory=self.root / "training/control-1-1c",
                run_name="r-1c",
                commit=COMMIT,
                kind=settings,
                branch=branch,
                gpu="G4",
                run_ledger=run_ledger,
                run_colab_budget_cu=300.0,
                harness=Path("/bin/true"),
                record=lambda info: None,
                notify=lambda msg: None,
                run_deadline=now[0] + 100_000.0,
                may_continue=lambda: True,
                expected_account_email="pinned@example.com",
                prepare_session_fn=fake_prepare,
                run_cycle_fn=fake_cycle,
                salvage_fn=lambda **_kw: None,
            )

        self.assertTrue(res.all_cycles_complete)
        self.assertTrue(res.cleaned_up)
        self.assertEqual(seen["session_name"], "minase-loop-r-1c-control-1-s2")
        # 1 cycle G4 reserves 91m -> work_deadline = 10000 + 81*60, salvage_deadline = 10000 + 91*60 - 120.
        self.assertAlmostEqual(seen["work_deadline"], 10000.0 + 81 * 60.0, places=3)
        self.assertAlmostEqual(seen["salvage_deadline"], 10000.0 + 91 * 60.0 - 120.0, places=3)
        # Signed balance_diff_cu preserves negative value (-100.0).
        settled = run_ledger._colab_budget_entries()[1]["r-1c:control-1:s2"]
        self.assertAlmostEqual(settled["balance_diff_cu"], -100.0, places=3)

    def test_recovery_unassigns_owned_before_failing_on_unknown_and_settles_unresolved_when_empty(self):
        # 1. Mixed owned + unknown assignment: owned endpoint MUST still be unassigned, settlement deferred.
        rl = ledger.RunLedger(self.root / "rec-mixed.jsonl")
        rl.append({
            "event_type": "intent_colab_create",
            "reservation_id": "rmix:control-1:s1",
            "branch_id": "control-1",
            "session_name": "minase-loop-rmix-control-1-s1",
            "gpu": "G4",
            "amount_cu": 20.0,
            "account_email": "user@example.com",
            "endpoint": "m-s-owned",
            "rate_cu_per_hour": 8.9,
            "started_at": 1000.0,
        })
        rl.reserve_colab_budget(
            reservation_id="rmix:control-1:s1", amount_cu=20.0, run_budget_cu=100.0,
            branch_id="control-1", session_name="minase-loop-rmix-control-1-s1", gpu="G4",
        )
        active = {"m-s-owned", "m-s-stranger"}
        unassigned = []
        notified = []

        def q_mixed():
            return colab_ops.ColabStateSnapshot(
                account_email="user@example.com",
                consumption=colab_ops.ColabConsumption(400.0, 8.9 if active else 0.0, len(active)),
                assignments=tuple(colab_ops.ColabAssignment(ep, "G4", "GPU", "STANDARD") for ep in sorted(active)),
            )

        def u_mixed(*, endpoint, expected_account_email, **_kw):
            active.discard(endpoint)
            unassigned.append(endpoint)
            return q_mixed()

        with (
            mock.patch("scripts.colab.colab_ops.query_state", side_effect=q_mixed),
            mock.patch("scripts.colab.colab_ops.unassign_and_verify", side_effect=u_mixed),
        ):
            ok = colab_rental.recover_colab_sessions(
                run_name="rmix", run_ledger=rl, notify=notified.append,
                expected_account_email="user@example.com", salvage_fn=lambda **_kw: None,
            )
        self.assertFalse(ok)
        self.assertEqual(unassigned, ["m-s-owned"])
        self.assertEqual(active, {"m-s-stranger"})
        self.assertTrue(notified)
        self.assertEqual(rl.colab_budget_summary(100.0)["reserved_cu"], 20.0)

        # 2. Unresolved creation intent (endpoint=None) settles conservatively once assignments are empty.
        rl2 = ledger.RunLedger(self.root / "rec-unresolved.jsonl")
        rl2.append({
            "event_type": "training_branch_registered",
            "branch_id": "control-1",
            "settings": {},
            "generation_seed_offset": 1_000_000,
            "train_seed_base": 1_000_000,
            "verdict": "renting",
        })
        rl2.append({
            "event_type": "intent_colab_create",
            "reservation_id": "runres:control-1:s1",
            "branch_id": "control-1",
            "session_name": "minase-loop-runres-control-1-s1",
            "gpu": "G4",
            "amount_cu": 13.5,
            "account_email": "user@example.com",
            "started_at": 1000.0,
        })
        rl2.reserve_colab_budget(
            reservation_id="runres:control-1:s1", amount_cu=13.5, run_budget_cu=100.0,
            branch_id="control-1", session_name="minase-loop-runres-control-1-s1", gpu="G4",
        )
        empty = colab_ops.ColabStateSnapshot(
            account_email="user@example.com",
            consumption=colab_ops.ColabConsumption(380.0, 0.0, 0),
            assignments=(),
        )
        with mock.patch("scripts.colab.colab_ops.query_state", return_value=empty):
            ok2 = colab_rental.recover_colab_sessions(
                run_name="runres", run_ledger=rl2, notify=lambda _m: None,
                expected_account_email="user@example.com",
            )
        self.assertTrue(ok2)
        self.assertEqual(rl2.derive_state().pending_colab_intents, {})
        self.assertAlmostEqual(rl2.colab_budget_summary(100.0)["spent_cu"], 13.5, places=4)
        self.assertEqual(rl2.derive_state().training_branches["control-1"].verdict, "held")

    def test_reconcile_startup_runs_vast_recovery_even_when_colab_recovery_fails(self):
        ws = self.root / "ws-indep"
        ws.mkdir()
        helper = test_loop_phase1.RunnerIntegrationFakeCommandTests()
        repo, _, data_loop, meta = helper._setup_fake_env(ws)
        for toml_file in (REPO_ROOT / "scripts/loop/kinds").glob("*.toml"):
            (repo / "scripts/loop/kinds" / toml_file.name).write_text(
                toml_file.read_text(encoding="utf-8"), encoding="utf-8"
            )
        test_loop_phase1._git(repo, "add", "scripts/loop/kinds")
        test_loop_phase1._git(repo, "commit", "-m", "chore: add kinds")
        _create_fake_inference_env(repo)
        az, _ = build_mini_alphazero_root(ws / "az")
        fake_bin = Path(meta["bin_dir"])
        old_path = os.environ["PATH"]
        os.environ["PATH"] = str(fake_bin) + os.pathsep + old_path
        try:
            snap = colab_ops.ColabStateSnapshot(
                account_email="user@example.com",
                consumption=colab_ops.ColabConsumption(500.0, 0.0, 0),
                assignments=(),
            )
            offer = make_offer(dph_total=0.5, storage_cost=0.1, inet_down_cost=0.001, inet_up_cost=0.001)
            with (
                mock.patch("scripts.colab.colab_ops.check_cli_version", return_value="0.7.5"),
                mock.patch("scripts.colab.colab_ops.query_state", return_value=snap),
                mock.patch("scripts.vast.zero.zero_vast.verify_parent_reference", return_value={"last_cycle": 100, "files": {}}),
                mock.patch("scripts.vast.zero.zero_vast.estimate_transfer_bytes",
                           return_value=zero_vast.TransferEstimate(1_000_000, 1_000_000)),
                mock.patch("scripts.vast.zero.rental.list_offers", return_value=[offer]),
            ):
                rc = loop.main(
                    self._base_start_argv(repo, data_loop, meta, "indep-rec")
                    + ["--colab-budget-cu", "200", "--colab-gpu", "G4", "--vast-budget-usd", "30",
                       "--notify-cmd", "/bin/true", "--alphazero-root", str(az)]
                )
            self.assertEqual(rc, 0)
            lr = runner.LoopRunner.load(repo_root=repo, data_loop_dir=data_loop, name="indep-rec")
            lr.run_ledger.append({
                "event_type": "intent_colab_create",
                "reservation_id": "indep-rec:control-1:s1",
                "branch_id": "control-1",
                "session_name": "minase-loop-indep-rec-control-1-s1",
                "gpu": "G4",
                "account_email": "user@example.com",
                "endpoint": "m-s-ep",
                "started_at": 1000.0,
            })
            vast_recovered = []
            with (
                mock.patch("scripts.colab.colab_ops.query_state", side_effect=colab_ops.ColabAuthError("expired")),
                mock.patch.object(lr, "_recover_training_rentals", side_effect=lambda: vast_recovered.append(True) or True),
            ):
                lr.reconcile_startup()
            self.assertEqual(vast_recovered, [True])
            self.assertEqual(lr.run_ledger.derive_state().run_status, "needs_investigation")

            # Also verify extend() clears colab_disabled_reason after recovery succeeds.
            lr.run_ledger.append({"event_type": "colab_reconciled", "reservation_id": "indep-rec:control-1:s1"})
            lr.run_ledger.append({"event_type": "colab_rental_disabled", "reason": "auth expired"})
            with mock.patch.object(lr, "_recover_training_rentals", return_value=True):
                lr.extend(add_workstation_budget_hours=1.0)
            self.assertIsNone(lr.run_ledger.derive_state().colab_disabled_reason)
            self.assertEqual(lr.run_ledger.derive_state().run_status, "interrupted")
        finally:
            os.environ["PATH"] = old_path

    def test_pinned_account_mismatch_and_rate_exceeds_limit_settles_at_actual_rate(self):
        az, _ = build_mini_alphazero_root(self.root / "az-rate")
        training_kind = kinds.load_kind_file(REPO_ROOT / "scripts/loop/kinds/training.toml")
        settings = {
            **training_kind.settings,
            "branch_from": 3,
            "cycles_per_branch": 1,
            "control_settings": {**training_kind.settings["control_settings"], "replay_buffer_games": 300},
        }
        branch = ledger.TrainingBranch(
            branch_id="control-1",
            settings=settings["control_settings"],
            generation_seed_offset=40_000_000,
            train_seed_base=4_000_000,
        )

        # 1. Account mismatch before create triggers needs_investigation without creating or switching.
        rl1 = ledger.RunLedger(self.root / "run-acct.jsonl")
        rl1.append({"event_type": "training_branch_registered", **vars(branch)})
        wrong_acct = colab_ops.ColabStateSnapshot(
            account_email="wrong@example.com",
            consumption=colab_ops.ColabConsumption(500.0, 0.0, 0),
            assignments=(),
        )
        notified = []
        with (
            mock.patch("scripts.colab.colab_ops.check_cli_version", return_value="0.7.5"),
            mock.patch("scripts.colab.colab_ops.query_state", return_value=wrong_acct),
            mock.patch("scripts.colab.colab_ops.create_session", side_effect=AssertionError("must not create")),
            mock.patch("scripts.vast.zero.zero_vast.verify_parent_reference", return_value={"last_cycle": 3, "files": {}}),
            mock.patch("scripts.vast.zero.zero_vast.ensure_source_archive", return_value=az / "src" / f"minase-{COMMIT}.tar"),
        ):
            res1 = colab_rental.run_colab_branch(
                repo=REPO_ROOT, root=az, directory=self.root / "training/acct",
                run_name="r-acct", commit=COMMIT, kind=settings, branch=branch, gpu="G4",
                run_ledger=rl1, run_colab_budget_cu=300.0, harness=Path("/bin/true"),
                record=lambda _i: None, notify=notified.append, run_deadline=2_000_000_000.0,
                may_continue=lambda: True, expected_account_email="pinned@example.com",
            )
        self.assertTrue(res1.needs_investigation)
        self.assertFalse(res1.switch_backend)
        self.assertTrue(notified)

        # 2. Observed rate (10.0) > max_cu_per_hour (8.9) settles at actual 10.0 without disabling Colab.
        rl2 = ledger.RunLedger(self.root / "run-rate.jsonl")
        rl2.append({"event_type": "training_branch_registered", **vars(branch)})
        now = [1000.0]
        active = set()

        def q_rate():
            return colab_ops.ColabStateSnapshot(
                account_email="pinned@example.com",
                consumption=colab_ops.ColabConsumption(500.0, 10.0 if active else 0.0, len(active)),
                assignments=tuple(colab_ops.ColabAssignment(ep, "G4", "GPU", "STANDARD") for ep in sorted(active)),
            )

        def c_rate(*, config_path, session_name, gpu, **_kw):
            ep = "m-s-highrate"
            config_path.parent.mkdir(parents=True, exist_ok=True)
            config_path.write_text(json.dumps({session_name: {"endpoint": ep}}), encoding="utf-8")
            active.add(ep)
            now[0] += 360.0  # 0.1 hours -> actual CU = 1.0 (not 0.89)
            return ep

        def u_rate(*, endpoint, expected_account_email, **_kw):
            active.discard(endpoint)
            return q_rate()

        with (
            mock.patch("scripts.colab.colab_ops.check_cli_version", return_value="0.7.5"),
            mock.patch("scripts.colab.colab_ops.query_state", side_effect=q_rate),
            mock.patch("scripts.colab.colab_ops.create_session", side_effect=c_rate),
            mock.patch("scripts.colab.colab_ops.unassign_and_verify", side_effect=u_rate),
            mock.patch("scripts.vast.zero.zero_vast.verify_parent_reference", return_value={"last_cycle": 3, "files": {}}),
            mock.patch("scripts.vast.zero.zero_vast.ensure_source_archive", return_value=az / "src" / f"minase-{COMMIT}.tar"),
            mock.patch("scripts.loop.colab_rental.time.time", side_effect=lambda: now[0]),
        ):
            res2 = colab_rental.run_colab_branch(
                repo=REPO_ROOT, root=az, directory=self.root / "training/rate",
                run_name="r-rate", commit=COMMIT, kind=settings, branch=branch, gpu="G4",
                run_ledger=rl2, run_colab_budget_cu=300.0, harness=Path("/bin/true"),
                record=lambda _i: None, notify=lambda _m: None, run_deadline=now[0] + 100_000.0,
                may_continue=lambda: True, expected_account_email="pinned@example.com",
                salvage_fn=lambda **_kw: None,
            )
        self.assertTrue(res2.cleaned_up)
        self.assertFalse(res2.all_cycles_complete)
        self.assertAlmostEqual(res2.actual_cost, 1.0, places=4)
        self.assertIsNone(rl2.derive_state().colab_disabled_reason)

    def test_colab_branch_resumes_from_completed_nas_cycles_and_switches_on_pre_session_refusals(self):
        az, parent = build_mini_alphazero_root(self.root / "az-colab-resume", cycles=3)
        zero_vast.prepare_parent_reference(alphazero_root=az, parent_run_dir=parent,
                                           target_base_dir="cycles-loop-rl3-base-v4", last_cycle=3)
        training_kind = kinds.load_kind_file(REPO_ROOT / "scripts/loop/kinds/training.toml")
        settings = {
            **training_kind.settings,
            "branch_from": 3,
            "cycles_per_branch": 2,
            "control_settings": {**training_kind.settings["control_settings"], "replay_buffer_games": 300},
        }
        branch = ledger.TrainingBranch(
            branch_id="control-2",
            settings=settings["control_settings"],
            generation_seed_offset=5_000_000,
            train_seed_base=3_000_000,
        )
        label = "minase-loop-r-cres-control-2"
        c4 = az / label / "cycle-0004"
        for sub in ("selfplay", "train", "check"):
            (c4 / sub).mkdir(parents=True, exist_ok=True)
        (c4 / "selfplay/chunk-00000.mnsd").write_bytes(b"c4-mnsd" * 20)
        (c4 / "selfplay/chunk-00000.json").write_text('{"chunk": 0}\n', encoding="utf-8")
        (c4 / "selfplay/config.json").write_text('{"games": 50}\n', encoding="utf-8")
        (c4 / "selfplay/summary.json").write_text(
            json.dumps({"games": 50, "chunks": 1, "training_positions": 2500,
                        "target_positions": 2500, "training_files": ["chunk-00000.mnsd"]}) + "\n",
            encoding="utf-8",
        )
        c4_bytes = b"c4-onnx" * 20
        c4_sha = hashlib.sha256(c4_bytes).hexdigest()
        base_sha = hashlib.sha256((az / "cycles-loop-rl3-base-v4/cycle-0003/train/model.onnx").read_bytes()).hexdigest()
        (c4 / "train/model.onnx").write_bytes(c4_bytes)
        (c4 / "train/checkpoint.pt").write_bytes(b"c4-ckpt" * 30)
        (c4 / "train/summary.json").write_text(
            json.dumps({"cycle": 4, "network_sha256": c4_sha,
                        "config": {"seed": branch.train_seed_base + 4}}) + "\n",
            encoding="utf-8",
        )
        (c4 / "check/pytorch.json").write_text('{"positions": 16}\n', encoding="utf-8")
        pub4 = az / "nets" / label / "cycle-0004.onnx"
        pub4.parent.mkdir(parents=True, exist_ok=True)
        pub4.write_bytes(c4_bytes)
        # Cycle 4 was previously completed on vast!
        (az / f"{label}.jsonl").write_text(
            json.dumps({
                **branch.settings, "cycle": 4, "cycles_dir": label,
                "base_cycles_dir": "cycles-loop-rl3-base-v4", "branch_from": 3,
                "generation_commit": COMMIT, "trainer_commit": COMMIT,
                "generation_seed_offset": branch.generation_seed_offset,
                "generation": {"seed": 4 * 10**9 + branch.generation_seed_offset, "network_sha256": base_sha},
                "network_sha256": c4_sha, "machine": {"kind": "vast", "vast_instance": 42},
            }) + "\n",
            encoding="utf-8",
        )
        (az / f"{label}-sessions.jsonl").write_text(json.dumps({"cycle": 4}) + "\n", encoding="utf-8")

        # 1. Three consecutive Colab allocation refusals before any Colab session starts MUST still switch_backend=True!
        rl_refuse = ledger.RunLedger(self.root / "run-cres-refuse.jsonl")
        rl_refuse.append({"event_type": "training_branch_registered", **vars(branch)})
        empty_snap = colab_ops.ColabStateSnapshot(
            account_email="pinned@example.com",
            consumption=colab_ops.ColabConsumption(500.0, 0.0, 0),
            assignments=(),
        )
        with (
            mock.patch("scripts.colab.colab_ops.check_cli_version", return_value="0.7.5"),
            mock.patch("scripts.colab.colab_ops.query_state", return_value=empty_snap),
            mock.patch("scripts.colab.colab_ops.create_session", side_effect=colab_ops.ColabAllocationRefused("503")),
        ):
            res_refuse = colab_rental.run_colab_branch(
                repo=REPO_ROOT, root=az, directory=self.root / "training/cres-refuse",
                run_name="r-cres", commit=COMMIT, kind=settings, branch=branch, gpu="G4",
                run_ledger=rl_refuse, run_colab_budget_cu=300.0, harness=Path("/bin/true"),
                record=lambda _i: None, notify=lambda _m: None, run_deadline=2_000_000_000.0,
                may_continue=lambda: True, expected_account_email="pinned@example.com",
            )
        self.assertTrue(res_refuse.switch_backend)
        self.assertEqual(res_refuse.completed_cycles, 1)

        # 2. When Colab allocates a session, it prepares from cycle 5 (skipping 4) and finishes cycle 5!
        rl_ok = ledger.RunLedger(self.root / "run-cres-ok.jsonl")
        rl_ok.append({"event_type": "training_branch_registered", **vars(branch)})
        active_eps = set()
        prepared_cycles = []
        executed_cycles = []

        def q_ok():
            return colab_ops.ColabStateSnapshot(
                account_email="pinned@example.com",
                consumption=colab_ops.ColabConsumption(500.0, 8.9 if active_eps else 0.0, len(active_eps)),
                assignments=tuple(colab_ops.ColabAssignment(ep, "G4", "GPU", "STANDARD") for ep in sorted(active_eps)),
            )

        def c_ok(*, config_path, session_name, **_kw):
            ep = "m-s-cres"
            config_path.parent.mkdir(parents=True, exist_ok=True)
            config_path.write_text(json.dumps({session_name: {"endpoint": ep}}), encoding="utf-8")
            active_eps.add(ep)
            return ep

        def u_ok(*, endpoint, **_kw):
            active_eps.discard(endpoint)
            return q_ok()

        def fake_prep(*, cycle, **_kw):
            prepared_cycles.append(cycle)
            return ("NVIDIA RTX PRO 6000 Blackwell Server Edition", "97887 MiB")

        def fake_run_c(*, cycle, **_kw):
            executed_cycles.append(cycle)
            c5 = az / label / f"cycle-{cycle:04d}"
            c5_bytes = b"c5-art"
            c5_sha = hashlib.sha256(c5_bytes).hexdigest()
            for name in ("train/model.onnx", "check/pytorch.json", "selfplay/chunk-00000.mnsd"):
                p = c5 / name
                p.parent.mkdir(parents=True, exist_ok=True)
                p.write_bytes(c5_bytes)
            (c5 / "selfplay/summary.json").write_text(
                json.dumps({"games": 50, "chunks": 1, "training_positions": 2500,
                            "target_positions": 2500, "training_files": ["chunk-00000.mnsd"]}) + "\n",
                encoding="utf-8",
            )
            (c5 / "train/summary.json").write_text(
                json.dumps({"cycle": cycle, "network_sha256": c5_sha,
                            "config": {"seed": branch.train_seed_base + cycle}}) + "\n",
                encoding="utf-8",
            )
            pub5 = az / "nets" / label / f"cycle-{cycle:04d}.onnx"
            pub5.write_bytes(c5_bytes)
            with (az / f"{label}.jsonl").open("a", encoding="utf-8") as f:
                f.write(json.dumps({
                    **branch.settings, "cycle": cycle, "cycles_dir": label,
                    "base_cycles_dir": "cycles-loop-rl3-base-v4", "branch_from": 3,
                    "generation_commit": COMMIT, "trainer_commit": COMMIT,
                    "generation_seed_offset": branch.generation_seed_offset,
                    "generation": {"seed": cycle * 10**9 + branch.generation_seed_offset, "network_sha256": c4_sha},
                    "network_sha256": c5_sha, "machine": {"kind": "colab"},
                }) + "\n")
            with (az / f"{label}-sessions.jsonl").open("a", encoding="utf-8") as f:
                f.write(json.dumps({"cycle": cycle}) + "\n")
            return True, None

        with (
            mock.patch("scripts.colab.colab_ops.check_cli_version", return_value="0.7.5"),
            mock.patch("scripts.colab.colab_ops.query_state", side_effect=q_ok),
            mock.patch("scripts.colab.colab_ops.create_session", side_effect=c_ok),
            mock.patch("scripts.colab.colab_ops.unassign_and_verify", side_effect=u_ok),
        ):
            res_ok = colab_rental.run_colab_branch(
                repo=REPO_ROOT, root=az, directory=self.root / "training/cres-ok",
                run_name="r-cres", commit=COMMIT, kind=settings, branch=branch, gpu="G4",
                run_ledger=rl_ok, run_colab_budget_cu=300.0, harness=Path("/bin/true"),
                record=lambda _i: None, notify=lambda _m: None, run_deadline=2_000_000_000.0,
                may_continue=lambda: True, expected_account_email="pinned@example.com",
                prepare_session_fn=fake_prep, run_cycle_fn=fake_run_c, salvage_fn=lambda **_kw: None,
            )
        self.assertEqual(prepared_cycles, [5])
        self.assertEqual(executed_cycles, [5])
        self.assertTrue(res_ok.all_cycles_complete)
        self.assertEqual(res_ok.completed_cycles, 2)
        self.assertEqual(res_ok.final_network_path, str(az / label / "cycle-0005/train/model.onnx"))

        # 3. Coordinator marks an already-completed branch on NAS as trained even when can_rent() is False!
        rl_done = ledger.RunLedger(self.root / "run-cres-done.jsonl")
        sh_done = ledger.SharedLedger(self.root / "sh-cres-done.jsonl")
        kind_def = replace(kinds.load_kind_file(REPO_ROOT / "scripts/loop/kinds/training.toml"), settings=settings)
        b_done = ledger.TrainingBranch(
            branch_id="control-2", settings=settings["control_settings"],
            generation_seed_offset=5_000_000, train_seed_base=3_000_000,
        )
        rl_done.append({"event_type": "training_branch_registered", **vars(b_done)})
        coord_done = training.TrainingBranchCoordinator(
            run_name="r-cres", alphazero_root=az, commit=COMMIT, kind=kind_def,
            run_ledger=rl_done, shared_ledger=sh_done, run_vast_budget_usd=30.0,
            external_rl3_spent_usd=0.0, offers_fn=lambda: [], session_fn=lambda: [],
            rent_fn=lambda _b: self.fail("must not rent when all cycles complete"),
            eval_fn=lambda _b, _s, _p: None, can_rent=lambda: False,
        )
        coord_done._train(b_done)
        self.assertEqual(rl_done.derive_state().training_branches["control-2"].verdict, "trained")

        # 4. On partial resume (1 of 2 cycles remaining, estimated_branch_hours=10.0), Vast reservation
        # uses 0.5 + 10.0 * (1 / 2) = 5.5h -> runtime 11.0h (39600s), accepting an offer with duration=39600s (< 20h)!
        (az / f"{label}.jsonl").write_text((az / f"{label}.jsonl").read_text().splitlines()[0] + "\n", encoding="utf-8")
        (az / f"{label}-sessions.jsonl").write_text(json.dumps({"cycle": 4}) + "\n", encoding="utf-8")
        short_offer = make_offer(dph_total=0.5, storage_cost=0.1, inet_down_cost=0.001, inet_up_cost=0.001, duration=39600)
        rl_part = ledger.RunLedger(self.root / "run-cres-part.jsonl")
        sh_part = ledger.SharedLedger(self.root / "sh-cres-part.jsonl")
        b_part = ledger.TrainingBranch(
            branch_id="control-2", settings=settings["control_settings"],
            generation_seed_offset=5_000_000, train_seed_base=3_000_000,
        )
        rl_part.append({"event_type": "training_branch_registered", **vars(b_part)})
        rented_quotes = []

        def fake_part_rent(br):
            rented_quotes.append(br.rental["quote"]["max_runtime_hours"])
            return training.VastBranchRunResult(
                completed_cycles=2, all_cycles_complete=True,
                final_network_path=str(az / label / "cycle-0005/train/model.onnx"),
                actual_cost_usd=1.0, destroyed=True, held_reason=None,
            )

        coord_part = training.TrainingBranchCoordinator(
            run_name="r-cres", alphazero_root=az, commit=COMMIT, kind=kind_def,
            run_ledger=rl_part, shared_ledger=sh_part, run_vast_budget_usd=30.0,
            external_rl3_spent_usd=0.0, offers_fn=lambda: [short_offer], session_fn=lambda: [],
            rent_fn=fake_part_rent, eval_fn=lambda _b, _s, _p: None,
        )
        coord_part._train(b_part)
        self.assertEqual(rented_quotes, [11.0])

    def test_run_colab_branch_preserves_completion_and_final_network_when_cleanup_fails(self):
        az = self.root / "az-colab-unclean"
        build_mini_alphazero_root(az)
        run_ledger = ledger.RunLedger(self.root / "run-colab-unclean.jsonl")
        kind = kinds.load_kind_file(REPO_ROOT / "scripts/loop/kinds/training.toml")
        settings = {
            **kind.settings,
            "branch_from": 3,
            "cycles_per_branch": 1,
            "control_settings": {**kind.settings["control_settings"], "replay_buffer_games": 300},
        }
        branch = ledger.TrainingBranch(
            branch_id="b0008",
            settings=settings["control_settings"],
            generation_seed_offset=10_000_000,
            train_seed_base=1_000_000,
        )
        run_ledger.append({"event_type": "training_branch_registered", **vars(branch)})
        now = [10_000.0]
        active = set()

        def fake_query():
            return colab_ops.ColabStateSnapshot(
                account_email="pinned@example.com",
                consumption=colab_ops.ColabConsumption(400.0, 8.9 if active else 0.0, len(active)),
                assignments=tuple(colab_ops.ColabAssignment(ep, "G4", "GPU", "STANDARD") for ep in sorted(active)),
            )

        def fake_create(*, config_path, session_name, gpu, **_kw):
            ep = "m-s-unclean"
            config_path.parent.mkdir(parents=True, exist_ok=True)
            config_path.write_text(json.dumps({session_name: {"endpoint": ep}}), encoding="utf-8")
            active.add(ep)
            return ep

        def fake_cycle(*, cycle, label, **_kw):
            now[0] += 600.0
            out = az / label / f"cycle-{cycle:04d}"
            for rel, body in (
                ("train/model.onnx", b"onnx-model"),
                ("train/checkpoint.pt", b"ckpt"),
                ("train/summary.json", b"{}"),
                ("check/pytorch.json", b"{}"),
                ("selfplay/summary.json", json.dumps({"games": 100, "chunks": 1, "training_files": ["chunk-00000.mnsd"]}).encode()),
                ("selfplay/chunk-00000.mnsd", b"mnsd"),
            ):
                p = out / rel
                p.parent.mkdir(parents=True, exist_ok=True)
                p.write_bytes(body)
            with (az / f"{label}.jsonl").open("a", encoding="utf-8") as fh:
                fh.write(json.dumps({"cycle": cycle, "machine": {"kind": "colab"}}) + "\n")
            return True, None

        with (
            mock.patch("scripts.colab.colab_ops.check_cli_version", return_value="0.7.5"),
            mock.patch("scripts.colab.colab_ops.query_state", side_effect=fake_query),
            mock.patch("scripts.colab.colab_ops.create_session", side_effect=fake_create),
            mock.patch("scripts.colab.colab_ops.unassign_and_verify", side_effect=colab_ops.ColabError("unassign timeout")),
            mock.patch("scripts.vast.zero.zero_vast.verify_parent_reference", return_value={"last_cycle": 3, "files": {}}),
            mock.patch("scripts.vast.zero.zero_vast.ensure_source_archive", return_value=az / "src" / f"minase-{COMMIT}.tar"),
            mock.patch("scripts.loop.colab_rental.time.time", side_effect=lambda: now[0]),
        ):
            res = colab_rental.run_colab_branch(
                repo=REPO_ROOT, root=az, directory=self.root / "training/b0008-unclean",
                run_name="r-unclean", commit=COMMIT, kind=settings, branch=branch, gpu="G4",
                run_ledger=run_ledger, run_colab_budget_cu=300.0, harness=Path("/bin/true"),
                record=lambda info: None, notify=lambda msg: None,
                run_deadline=now[0] + 100_000.0, may_continue=lambda: True,
                expected_account_email="pinned@example.com",
                prepare_session_fn=lambda **_kw: ("NVIDIA RTX PRO 6000 Blackwell Server Edition", "97887 MiB"),
                run_cycle_fn=fake_cycle, salvage_fn=lambda **_kw: None,
            )

        self.assertTrue(res.all_cycles_complete)
        self.assertEqual(res.final_network_path, str(az / "minase-loop-r-unclean-b0008/cycle-0004/train/model.onnx"))
        self.assertFalse(res.cleaned_up)
        self.assertTrue(res.needs_investigation)


if __name__ == "__main__":
    unittest.main()
