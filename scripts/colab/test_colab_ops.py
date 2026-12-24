#!/usr/bin/env python3
"""Spec-first tests for scripts/colab/colab_ops.py (Phase 7b)."""

import json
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


class ColabParsingUnitTests(unittest.TestCase):
    def test_parse_cli_version_accepts_only_expected_version(self):
        self.assertEqual(colab_ops.parse_cli_version("Version: 0.7.5\n"), "0.7.5")
        self.assertEqual(
            colab_ops.parse_cli_version("[colab] update notice\nVersion: 0.7.5\n"),
            "0.7.5",
        )
        for bad in ("Version: 0.8.0\n", "Version: 0.7.4\n", "", "0.7.5\n"):
            with self.subTest(bad=bad):
                with self.assertRaises(colab_ops.ColabError):
                    colab_ops.parse_cli_version(bad)

    def test_validate_gpu_inventory_requires_exact_single_gpu_match(self):
        self.assertEqual(
            colab_ops.validate_gpu_inventory("L4", "NVIDIA L4, 23034 MiB\n"),
            ("NVIDIA L4", "23034 MiB"),
        )
        self.assertEqual(
            colab_ops.validate_gpu_inventory("A100", "NVIDIA A100-SXM4-40GB, 40960 MiB\n"),
            ("NVIDIA A100-SXM4-40GB", "40960 MiB"),
        )
        self.assertEqual(
            colab_ops.validate_gpu_inventory("A100", "NVIDIA A100-SXM4-80GB, 81920 MiB\n"),
            ("NVIDIA A100-SXM4-80GB", "81920 MiB"),
        )
        self.assertEqual(
            colab_ops.validate_gpu_inventory(
                "G4",
                "NVIDIA RTX PRO 6000 Blackwell Server Edition, 97887 MiB\n",
            ),
            ("NVIDIA RTX PRO 6000 Blackwell Server Edition", "97887 MiB"),
        )
        rejects = [
            ("L4", "NVIDIA L40, 46068 MiB\n"),
            ("L4", "NVIDIA L40S, 46068 MiB\n"),
            ("G4", "NVIDIA GeForce RTX 5090 Blackwell, 32607 MiB\n"),
            ("G4", "NVIDIA L4, 23034 MiB\n"),
            ("G4", ""),
            (
                "G4",
                "NVIDIA RTX PRO 6000 Blackwell Server Edition, 97887 MiB\n"
                "NVIDIA RTX PRO 6000 Blackwell Server Edition, 97887 MiB\n",
            ),
            ("L4", "NVIDIA L4, 0 MiB\n"),
            ("T4", "Tesla T4, 15360 MiB\n"),
        ]
        for gpu_kind, output in rejects:
            with self.subTest(gpu_kind=gpu_kind, output=output):
                with self.assertRaises(colab_ops.ColabError):
                    colab_ops.validate_gpu_inventory(gpu_kind, output)

    def test_classify_new_failure_distinguishes_refused_auth_and_ambiguous(self):
        self.assertEqual(
            colab_ops.classify_new_failure(
                1, "", "[colab] Allocation refused (precondition failed)."
            ),
            "refused",
        )
        self.assertEqual(
            colab_ops.classify_new_failure(
                1, "", "[colab] Backend rejected accelerator 'G4'."
            ),
            "refused",
        )
        self.assertEqual(
            colab_ops.classify_new_failure(
                1, "", "ColabRequestError: Failed to issue request POST /tun/m/assign: Service Unavailable"
            ),
            "refused",
        )
        self.assertEqual(
            colab_ops.classify_new_failure(
                1, "", "Enter the authorization code: EOFError"
            ),
            "auth",
        )
        self.assertEqual(
            colab_ops.classify_new_failure(
                1, "", "HTTP 401 Unauthorized"
            ),
            "auth",
        )
        self.assertEqual(
            colab_ops.classify_new_failure(
                1, "", "Connection reset by peer"
            ),
            "ambiguous",
        )

    def test_ssh_proxy_command_uses_config_and_forbids_session_flag(self):
        cfg = Path("/tmp/run-colab/s1-sessions.json")
        proxy = colab_ops.build_ssh_proxy_command(cfg)
        self.assertIn("--config", proxy)
        self.assertIn(str(cfg), proxy)
        self.assertIn("ssh --proxy-mode", proxy)
        self.assertNotIn(" -s ", proxy)
        self.assertNotIn("--session", proxy)
        opts = colab_ops.build_ssh_options(cfg, colab_ops.control_socket_path("s1"))
        self.assertEqual(opts[0], "ssh")
        proxy_opt = next(arg for arg in opts if arg.startswith("ProxyCommand="))
        self.assertNotIn(" -s ", proxy_opt)
        self.assertIn(str(cfg), proxy_opt)
        ctrl = colab_ops.control_socket_path("minase-loop-very-long-run-name-control-1-s1")
        self.assertLess(len(str(ctrl)), 80)
        self.assertEqual(ctrl, colab_ops.control_socket_path("minase-loop-very-long-run-name-control-1-s1"))
        with self.assertRaises(ValueError):
            colab_ops.control_socket_path("")

    def test_session_name_matching_avoids_hyphen_prefix_collision(self):
        name = colab_ops.colab_session_name("test", "control-1", 1)
        self.assertEqual(name, "minase-loop-test-control-1-s1")
        self.assertTrue(colab_ops.is_run_colab_session_name("minase-loop-test-control-1-s1", "test"))
        self.assertTrue(colab_ops.is_run_colab_session_name("minase-loop-test-control-2-s3", "test"))
        self.assertTrue(colab_ops.is_run_colab_session_name("minase-loop-test-b0001-s2", "test"))
        self.assertFalse(colab_ops.is_run_colab_session_name("minase-loop-test-2-control-1-s1", "test"))
        self.assertFalse(colab_ops.is_run_colab_session_name("minase-loop-test-control-1", "test"))
        self.assertFalse(colab_ops.is_run_colab_session_name("minase-loop-test-b0001-s0", "test"))
        self.assertFalse(colab_ops.is_run_colab_session_name(None, "test"))

    def test_read_endpoint_from_config_reads_real_file(self):
        with tempfile.TemporaryDirectory() as tmp:
            cfg = Path(tmp) / "sessions.json"
            self.assertIsNone(colab_ops.read_endpoint_from_config(cfg, "s1"))
            cfg.write_text(
                json.dumps({"s1": {"name": "s1", "endpoint": "m-s-xyz789"}}),
                encoding="utf-8",
            )
            self.assertEqual(colab_ops.read_endpoint_from_config(cfg, "s1"), "m-s-xyz789")
            self.assertIsNone(colab_ops.read_endpoint_from_config(cfg, "s2"))
            # Reject malformed entries or empty endpoints strictly.
            cfg.write_text(json.dumps(["not-a-dict"]), encoding="utf-8")
            with self.assertRaises(colab_ops.ColabError):
                colab_ops.read_endpoint_from_config(cfg, "s1")
            cfg.write_text(json.dumps({"s1": {"endpoint": ""}}), encoding="utf-8")
            with self.assertRaises(colab_ops.ColabError):
                colab_ops.read_endpoint_from_config(cfg, "s1")


class ColabCommandBoundaryTests(unittest.TestCase):
    def test_create_session_handles_success_refusal_and_ambiguous_timeout_without_unassign(self):
        with tempfile.TemporaryDirectory() as tmp:
            cfg = Path(tmp) / "s1.json"

            # 1. Success writes endpoint in config and returns it.
            def fake_run_ok(argv, **kwargs):
                self.assertEqual(kwargs.get("stdin"), subprocess.DEVNULL)
                self.assertEqual(kwargs["env"]["COLAB_CLI_ASSIGN_RETRIES"], "0")
                self.assertEqual(kwargs["env"]["COLAB_CLI_REQUEST_TIMEOUT"], "60")
                self.assertIn("--config", argv)
                cfg.write_text(
                    json.dumps({"minase-loop-r1-control-1-s1": {"endpoint": "m-s-111"}}),
                    encoding="utf-8",
                )
                return subprocess.CompletedProcess(argv, 0, "[colab] Session READY.\n", "")

            with mock.patch("scripts.colab.colab_ops.subprocess.run", side_effect=fake_run_ok):
                ep = colab_ops.create_session(
                    config_path=cfg,
                    session_name="minase-loop-r1-control-1-s1",
                    gpu="G4",
                )
            self.assertEqual(ep, "m-s-111")

            # 2. Refusal with empty assignment list raises ColabAllocationRefused.
            cfg2 = Path(tmp) / "s2.json"
            empty_snap = colab_ops.ColabStateSnapshot(
                account_email="user@example.com",
                consumption=colab_ops.ColabConsumption(100.0, 0.0, 0),
                assignments=(),
            )
            with (
                mock.patch(
                    "scripts.colab.colab_ops.subprocess.run",
                    return_value=subprocess.CompletedProcess(
                        [], 1, "", "[colab] Allocation refused (precondition failed)."
                    ),
                ),
                mock.patch("scripts.colab.colab_ops.query_state", return_value=empty_snap),
            ):
                with self.assertRaises(colab_ops.ColabAllocationRefused):
                    colab_ops.create_session(
                        config_path=cfg2,
                        session_name="minase-loop-r1-control-1-s2",
                        gpu="G4",
                    )

            # 3. Timeout with orphan assignment present raises ColabAmbiguousCreateError and never calls unassign.
            cfg3 = Path(tmp) / "s3.json"
            orphan_snap = colab_ops.ColabStateSnapshot(
                account_email="user@example.com",
                consumption=colab_ops.ColabConsumption(100.0, 8.9, 1),
                assignments=(colab_ops.ColabAssignment("m-s-orphan", "G4", "GPU", "STANDARD"),),
            )
            with (
                mock.patch(
                    "scripts.colab.colab_ops.subprocess.run",
                    side_effect=subprocess.TimeoutExpired(["colab"], 10),
                ),
                mock.patch("scripts.colab.colab_ops.query_state", return_value=orphan_snap),
                mock.patch("scripts.colab.colab_ops.unassign_and_verify") as mock_unassign,
            ):
                with self.assertRaises(colab_ops.ColabAmbiguousCreateError):
                    colab_ops.create_session(
                        config_path=cfg3,
                        session_name="minase-loop-r1-control-1-s3",
                        gpu="G4",
                    )
                mock_unassign.assert_not_called()

    def test_unassign_and_verify_checks_account_and_endpoint_absence(self):
        gone_snap = colab_ops.ColabStateSnapshot(
            account_email="user@example.com",
            consumption=colab_ops.ColabConsumption(95.0, 0.0, 0),
            assignments=(),
        )
        still_there_snap = colab_ops.ColabStateSnapshot(
            account_email="user@example.com",
            consumption=colab_ops.ColabConsumption(95.0, 8.9, 1),
            assignments=(colab_ops.ColabAssignment("m-s-ep1", "G4", "GPU", "STANDARD"),),
        )
        wrong_account_snap = colab_ops.ColabStateSnapshot(
            account_email="other@example.com",
            consumption=colab_ops.ColabConsumption(50.0, 0.0, 0),
            assignments=(),
        )

        # Success when endpoint disappears under the same account.
        with (
            mock.patch("scripts.colab.colab_ops._run_query", return_value={"unassigned": True}),
            mock.patch("scripts.colab.colab_ops.query_state", return_value=gone_snap),
        ):
            snap = colab_ops.unassign_and_verify(
                endpoint="m-s-ep1",
                expected_account_email="user@example.com",
            )
        self.assertEqual(snap.account_email, "user@example.com")

        # Failure when endpoint still appears even if unassign returned ok.
        with (
            mock.patch("scripts.colab.colab_ops._run_query", return_value={"unassigned": True}),
            mock.patch("scripts.colab.colab_ops.query_state", return_value=still_there_snap),
            mock.patch("scripts.colab.colab_ops.time.sleep"),
        ):
            with self.assertRaises(colab_ops.ColabStopUnconfirmedError):
                colab_ops.unassign_and_verify(
                    endpoint="m-s-ep1",
                    expected_account_email="user@example.com",
                )

        # Failure when assignments_count disagrees with empty assignments list.
        inconsistent_snap = colab_ops.ColabStateSnapshot(
            account_email="user@example.com",
            consumption=colab_ops.ColabConsumption(95.0, 0.0, 1),
            assignments=(),
        )
        with (
            mock.patch("scripts.colab.colab_ops._run_query", return_value={"unassigned": True}),
            mock.patch("scripts.colab.colab_ops.query_state", return_value=inconsistent_snap),
            mock.patch("scripts.colab.colab_ops.time.sleep"),
        ):
            with self.assertRaises(colab_ops.ColabStopUnconfirmedError):
                colab_ops.unassign_and_verify(
                    endpoint="m-s-ep1",
                    expected_account_email="user@example.com",
                )

        # Failure when authenticated account changed.
        with (
            mock.patch("scripts.colab.colab_ops._run_query", return_value={"unassigned": True}),
            mock.patch("scripts.colab.colab_ops.query_state", return_value=wrong_account_snap),
        ):
            with self.assertRaises(colab_ops.ColabStopUnconfirmedError):
                colab_ops.unassign_and_verify(
                    endpoint="m-s-ep1",
                    expected_account_email="user@example.com",
                )

    def test_query_state_timeout_raises_auth_error(self):
        with (
            mock.patch("scripts.colab.colab_ops.resolve_colab_python", return_value=Path(sys.executable)),
            mock.patch(
                "scripts.colab.colab_ops.subprocess.run",
                side_effect=subprocess.TimeoutExpired(["python"], 60),
            ),
        ):
            with self.assertRaises(colab_ops.ColabAuthError):
                colab_ops.query_state()


if __name__ == "__main__":
    unittest.main()
