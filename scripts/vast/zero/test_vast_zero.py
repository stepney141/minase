#!/usr/bin/env python3
"""Spec-first unit tests for scripts/vast/zero parent setup, offer selection, reservation, and lifecycle."""

from contextlib import redirect_stderr, redirect_stdout
import hashlib
import io
import json
import os
from pathlib import Path
import shutil
import stat
import subprocess
import sys
import tempfile
from types import SimpleNamespace
import unittest
from unittest import mock

REPO_ROOT = Path(__file__).resolve().parents[3]
if str(REPO_ROOT) not in sys.path:
    sys.path.insert(0, str(REPO_ROOT))

from scripts.vast.common import common as vast_common
from scripts.vast.zero import rental, zero_vast

_ORIG_VAST_COMMON = {
    name: getattr(vast_common, name) for name in ("wait_running", "stop", "destroy", "instance")
}


COMMIT = "a" * 40


def _sha256_bytes(data: bytes) -> str:
    return hashlib.sha256(data).hexdigest()


def build_mini_alphazero_root(root: Path, *, cycles: int = 3) -> tuple[Path, Path]:
    """Create a miniature cycles-rl2-az and experiments/rl2-c100-extra/run-3 layout."""
    az = root / "alphazero"
    series = az / "cycles-rl2-az"
    for cycle in range(1, cycles + 1):
        sp = series / f"cycle-{cycle:04d}" / "selfplay"
        sp.mkdir(parents=True)
        c0 = f"cycle-{cycle}-chunk-0".encode("utf-8") * 50
        c1 = f"cycle-{cycle}-chunk-1".encode("utf-8") * 60
        (sp / "chunk-00000.mnsd").write_bytes(c0)
        (sp / "chunk-00000.json").write_text('{"chunk": 0}\n', encoding="utf-8")
        (sp / "chunk-00001.mnsd").write_bytes(c1)
        (sp / "chunk-00001.json").write_text('{"chunk": 1}\n', encoding="utf-8")
        (sp / "config.json").write_text(
            json.dumps({"generation_commit": COMMIT, "games": 100}) + "\n",
            encoding="utf-8",
        )
        (sp / "summary.json").write_text(
            json.dumps(
                {
                    "games": 100,
                    "chunks": 2,
                    "training_positions": 5000,
                    "target_positions": 5000,
                    "training_files": ["chunk-00000.mnsd", "chunk-00001.mnsd"],
                    "resign_calibration_games": [],
                }
            )
            + "\n",
            encoding="utf-8",
        )
        # Original cycle-last train/check that MUST be replaced by parent run-3 in target base.
        if cycle == cycles:
            tr = series / f"cycle-{cycle:04d}" / "train"
            tr.mkdir(parents=True)
            (tr / "model.onnx").write_bytes(b"old-c100-onnx")
            (tr / "checkpoint.pt").write_bytes(b"old-c100-ckpt")
            (tr / "summary.json").write_text('{"cycle": 3, "old": true}\n', encoding="utf-8")

    parent = az / "experiments/rl2-c100-extra/run-3"
    (parent / "train").mkdir(parents=True)
    (parent / "check").mkdir(parents=True)
    (parent / "check-workstation/trt-cache").mkdir(parents=True)
    (parent / "train/model.onnx").write_bytes(b"parent-extra100-onnx" * 40)
    (parent / "train/checkpoint.pt").write_bytes(b"parent-extra100-ckpt" * 80)
    (parent / "train/summary.json").write_text(
        json.dumps({"cycle": cycles, "network_sha256": _sha256_bytes(b"parent-extra100-onnx" * 40)}) + "\n",
        encoding="utf-8",
    )
    (parent / "check/pytorch.json").write_text('{"positions": 16}\n', encoding="utf-8")
    (parent / "check-workstation/summary.json").write_text('{"results": []}\n', encoding="utf-8")
    (parent / "check-workstation/cpu-b1.compare.json").write_text('{"ok": true}\n', encoding="utf-8")
    (parent / "check-workstation/trt-cache/engine.plan").write_bytes(b"ignore-trt-cache")

    src = az / "src"
    src.mkdir(parents=True)
    (src / f"minase-{COMMIT}.tar").write_bytes(b"source-archive" * 100)
    (src / zero_vast.ORT_ARCHIVE).write_bytes(b"ort-archive" * 100)
    return az, parent


def make_offer(**overrides) -> dict:
    base = {
        "id": 1001,
        "gpu_name": "RTX_4090",
        "num_gpus": 4,
        "gpu_ram": 24564,
        "compute_cap": 890,
        "dlperf": 380.0,
        "reliability2": 0.995,
        "verification": "verified",
        "rentable": True,
        "direct_port_count": 4,
        "cuda_max_good": 13.0,
        "driver_version": "580.159.03",
        "disk_space": 150.0,
        "cpu_cores_effective": 32.0,
        "cpu_ram": 131072,
        "pcie_bw": 21.5,
        "duration": 86400.0,
        "dph_total": 1.80,
        "storage_cost": 0.30,
        "inet_up_cost": 0.01,
        "inet_down_cost": 0.008,
        "inet_up": 1000.0,
        "inet_down": 1200.0,
    }
    base.update(overrides)
    return base


class ParentReferenceTests(unittest.TestCase):
    def setUp(self):
        self._tmp = tempfile.TemporaryDirectory(prefix="minase-vast-zero-ref-")
        self.addCleanup(self._tmp.cleanup)
        self.root = Path(self._tmp.name)

    def test_prepare_and_verify_hardlinks_teachers_replaces_parent_net_and_forbids_symlinks(self):
        az, parent = build_mini_alphazero_root(self.root, cycles=3)
        target = az / "cycles-loop-rl3-base"
        manifest = zero_vast.prepare_parent_reference(
            alphazero_root=az,
            source_series="cycles-rl2-az",
            parent_run_dir=parent,
            target_base_dir="cycles-loop-rl3-base",
            last_cycle=3,
        )
        self.assertTrue((target / "reference-manifest.json").is_file())
        self.assertEqual(manifest["last_cycle"], 3)

        # Selfplay summaries and MNSD files must be hardlinks (same inode) with zero symlinks.
        for path in target.rglob("*"):
            self.assertFalse(path.is_symlink(), f"unexpected symlink: {path}")
        for cycle in range(1, 4):
            for rel in ("selfplay/summary.json", "selfplay/chunk-00000.mnsd", "selfplay/chunk-00001.mnsd"):
                src_file = az / "cycles-rl2-az" / f"cycle-{cycle:04d}" / rel
                dst_file = target / f"cycle-{cycle:04d}" / rel
                self.assertEqual(os.stat(src_file).st_ino, os.stat(dst_file).st_ino, rel)

        # Final cycle train/ and check/ must come from parent run-3, excluding trt-cache.
        self.assertEqual(
            (target / "cycle-0003/train/model.onnx").read_bytes(),
            (parent / "train/model.onnx").read_bytes(),
        )
        self.assertEqual(
            (target / "cycle-0003/train/checkpoint.pt").read_bytes(),
            (parent / "train/checkpoint.pt").read_bytes(),
        )
        self.assertEqual(
            (target / "cycle-0003/check/pytorch.json").read_bytes(),
            (parent / "check/pytorch.json").read_bytes(),
        )
        for name in ("summary.json", "cpu-b1.compare.json"):
            with self.subTest(workstation_output=name):
                contents = (parent / "check-workstation" / name).read_bytes()
                relative = f"cycle-0003/check/{name}"
                self.assertTrue((target / relative).is_file(), relative)
                self.assertEqual((target / relative).read_bytes(), contents)
                self.assertEqual(manifest["files"][relative], _sha256_bytes(contents))
        self.assertFalse((target / "cycle-0003/check/trt-cache").exists())

        # Verification passes on unmodified directory and fails if any teacher or summary changes.
        zero_vast.verify_parent_reference(target)
        corrupted = target / "cycle-0002/selfplay/chunk-00000.mnsd"
        original_bytes = corrupted.read_bytes()
        corrupted.unlink()
        corrupted.write_bytes(b"tampered")
        with self.assertRaisesRegex(ValueError, "SHA-256|checksum"):
            zero_vast.verify_parent_reference(target)
        corrupted.write_bytes(original_bytes)
        zero_vast.verify_parent_reference(target)

    def test_prepare_rejects_symlink_in_source_series(self):
        az, parent = build_mini_alphazero_root(self.root, cycles=2)
        chunk = az / "cycles-rl2-az/cycle-0001/selfplay/chunk-00000.mnsd"
        moved = self.root / "external.mnsd"
        moved.write_bytes(chunk.read_bytes())
        chunk.unlink()
        chunk.symlink_to(moved)
        with self.assertRaisesRegex(ValueError, "symlink"):
            zero_vast.prepare_parent_reference(
                alphazero_root=az,
                source_series="cycles-rl2-az",
                parent_run_dir=parent,
                target_base_dir="cycles-loop-rl3-base",
                last_cycle=2,
            )

    def test_prepare_and_verify_reject_missing_chunk_listed_in_summary_and_mismatched_last_cycle(self):
        az, parent = build_mini_alphazero_root(self.root, cycles=2)
        missing_chunk = az / "cycles-rl2-az/cycle-0002/selfplay/chunk-00001.mnsd"
        saved_bytes = missing_chunk.read_bytes()
        missing_chunk.unlink()
        with self.assertRaises(ValueError):
            zero_vast.prepare_parent_reference(
                alphazero_root=az,
                source_series="cycles-rl2-az",
                parent_run_dir=parent,
                target_base_dir="cycles-loop-rl3-base",
                last_cycle=2,
            )

        missing_chunk.write_bytes(saved_bytes)
        target = az / "cycles-loop-rl3-base"
        zero_vast.prepare_parent_reference(
            alphazero_root=az,
            source_series="cycles-rl2-az",
            parent_run_dir=parent,
            target_base_dir="cycles-loop-rl3-base",
            last_cycle=2,
        )
        zero_vast.verify_parent_reference(target, expected_last_cycle=2)
        with self.assertRaises(ValueError):
            zero_vast.verify_parent_reference(target, expected_last_cycle=100)

        # Even if manifest were forged without chunk-00001.mnsd, summary.json requires it.
        manifest_path = target / "reference-manifest.json"
        manifest = json.loads(manifest_path.read_text(encoding="utf-8"))
        del manifest["files"]["cycle-0002/selfplay/chunk-00001.mnsd"]
        (target / "cycle-0002/selfplay/chunk-00001.mnsd").unlink()
        manifest_path.write_text(json.dumps(manifest) + "\n", encoding="utf-8")
        with self.assertRaises(ValueError):
            zero_vast.verify_parent_reference(target, expected_last_cycle=2)

        # The training list names a missing file outside the numbered chunk sequence.
        missing_name = "chunk-00010.mnsd"
        folder = az / "cycles-rl2-az/cycle-0002/selfplay"
        summary_path = folder / "summary.json"
        summary = json.loads(summary_path.read_text())
        summary["training_files"].append(missing_name)
        summary_path.write_text(json.dumps(summary))
        with self.assertRaisesRegex(ValueError, missing_name):
            zero_vast.prepare_parent_reference(
                alphazero_root=az, parent_run_dir=parent,
                target_base_dir="other-reference", last_cycle=2,
            )


class TransferEstimateTests(unittest.TestCase):
    def setUp(self):
        self._tmp = tempfile.TemporaryDirectory(prefix="minase-vast-zero-quote-")
        self.addCleanup(self._tmp.cleanup)
        self.root = Path(self._tmp.name)
        self.az, self.parent = build_mini_alphazero_root(self.root, cycles=3)
        for cycle, size in ((1, 11), (2, 23), (3, 37)):
            folder = self.az / "cycles-rl2-az" / f"cycle-{cycle:04d}/selfplay"
            (folder / "chunk-00000.mnsd").write_bytes(b"a" * size)
            (folder / "chunk-00001.mnsd").write_bytes(b"b" * (size + 1))
        zero_vast.prepare_parent_reference(
            alphazero_root=self.az,
            source_series="cycles-rl2-az",
            parent_run_dir=self.parent,
            target_base_dir="cycles-loop-rl3-base",
            last_cycle=3,
        )

    def test_transfer_estimate_applies_replay_cap_and_one_retry_multiplier(self):
        base = self.az / "cycles-loop-rl3-base"
        replay = (
            "cycle-0002/selfplay/chunk-00000.mnsd", "cycle-0002/selfplay/chunk-00001.mnsd",
            "cycle-0003/selfplay/chunk-00000.mnsd", "cycle-0003/selfplay/chunk-00001.mnsd",
        )
        selected = zero_vast.replay_upload_files(base, 3, 200)
        self.assertCountEqual([str(path.relative_to(base)) for path in selected], replay)
        opts = dict(alphazero_root=self.az, base_cycles_dir=base.name, branch_from=3, commit=COMMIT)
        est_200 = zero_vast.estimate_transfer_bytes(**opts, num_cycles=1, replay_buffer_games=200)
        est_300 = zero_vast.estimate_transfer_bytes(**opts, num_cycles=3, replay_buffer_games=300)
        final = base / "cycle-0003"
        launch_scripts = REPO_ROOT / "scripts/vast/zero"
        sent = sum(path.stat().st_size for path in (
            *(base / name for name in replay),
            final / "train/checkpoint.pt", final / "train/model.onnx", final / "check/pytorch.json",
            self.az / "src" / f"minase-{COMMIT}.tar", self.az / "src" / zero_vast.ORT_ARCHIVE,
            launch_scripts / "vast-setup.sh", launch_scripts / "check_outputs.py",
        ))
        self.assertEqual(est_200.upload_bytes_cap, 2 * sent)
        # Expanding the replay cap adds the 11- and 12-byte chunks from cycle 1, plus one retry.
        self.assertEqual(est_300.upload_bytes_cap - est_200.upload_bytes_cap, 46)

        received = sum((final / name).stat().st_size for name in (
            "selfplay/summary.json", "selfplay/config.json",
            "selfplay/chunk-00000.mnsd", "selfplay/chunk-00000.json",
            "selfplay/chunk-00001.mnsd", "selfplay/chunk-00001.json",
            "train/checkpoint.pt", "train/model.onnx", "train/summary.json",
            "check/pytorch.json", "check/summary.json", "check/cpu-b1.compare.json",
        ))
        self.assertEqual(est_200.download_bytes_cap, 2 * received)
        self.assertEqual(est_300.download_bytes_cap, 6 * received)

        (self.az / "src" / zero_vast.ORT_ARCHIVE).unlink()
        with self.assertRaisesRegex(ValueError, "missing regular file"):
            zero_vast.estimate_transfer_bytes(**opts, num_cycles=1, replay_buffer_games=200)


class ReservationTests(unittest.TestCase):
    def test_reservation_includes_both_transfer_directions_and_stopped_disk(self):
        offer = make_offer(
            dph_total=2.0,
            storage_cost=0.36,
            inet_down_cost=0.01,
            inet_up_cost=0.03,
        )
        quote = zero_vast.compute_reservation(
            offer,
            estimated_branch_hours=3.0,
            disk_gb=100,
            upload_bytes_cap=10_000_000_000,    # 10 GB uploaded -> billed at inet_down_cost = $0.10
            download_bytes_cap=5_000_000_000,   # 5 GB downloaded -> billed at inet_up_cost = $0.15
        )
        self.assertEqual(quote.max_runtime_hours, 6.0)
        self.assertEqual(quote.self_stop_hours, 5.5)
        self.assertAlmostEqual(quote.compute_usd, 12.0, places=12)
        self.assertAlmostEqual(quote.transfer_cap_usd, 0.25, places=12)
        # 100 GB * $0.36 / 720 h * 168 h = $8.40
        self.assertAlmostEqual(quote.stopped_disk_7d_usd, 8.40, places=12)
        self.assertAlmostEqual(quote.total_usd, 20.65, places=12)

    def test_offer_is_accepted_at_budget_but_not_below_it(self):
        # Six hours at $2/hour, seven stopped days of 100 GB at $0.375/GB-month,
        # and 10 GB in / 5 GB out at $0.01 / $0.03 per GB: $12 + $8.75 + $0.25.
        offer = make_offer(dph_total=2, storage_cost=0.375, inet_down_cost=0.01, inet_up_cost=0.03)
        for budget, expected_ids in ((21.0, [1001]), (20.99, [])):
            with self.subTest(budget=budget):
                selected = zero_vast.select_offers(
                    [offer], available_budget_usd=budget, estimated_branch_hours=3,
                    disk_gb=100, upload_bytes_cap=10_000_000_000, download_bytes_cap=5_000_000_000,
                )
                self.assertEqual([row["id"] for row, _ in selected], expected_ids)


class OfferSelectionTests(unittest.TestCase):
    def test_filters_technical_specs_without_gpu_name_and_sorts_by_hourly_price(self):
        good_boundary_1gpu = make_offer(
            id=1, gpu_name="RTX_5080", num_gpus=1, gpu_ram=16000, compute_cap=800, dlperf=64.0,
            inet_down=500.0, inet_up=200.0,
            cpu_cores_effective=8.0, cpu_ram=32768, dph_total=0.95,
        )
        good_2gpu_5090 = make_offer(
            id=2, gpu_name="RTX_5090", num_gpus=2, cpu_cores_effective=16.0, cpu_ram=65536, dph_total=1.40,
        )
        good_4gpu_4090 = make_offer(
            id=3, gpu_name="RTX_4090", num_gpus=4, cpu_cores_effective=32.0, cpu_ram=131072, dph_total=1.20,
        )
        good_1gpu_a100_low_fp32_flops = make_offer(
            id=4, gpu_name="A100_SXM4", num_gpus=1, gpu_ram=40960, compute_cap=800, dlperf=95.5,
            total_flops=15.6, cpu_cores_effective=8.0, cpu_ram=32768, dph_total=1.10,
        )
        bad_offers = [
            make_offer(id=10, num_gpus=3),
            make_offer(id=11, num_gpus=8, cpu_cores_effective=64.0, cpu_ram=262144),
            make_offer(id=12, reliability2=0.98),       # must be strictly > 0.98
            make_offer(id=13, verification="unverified"),
            make_offer(id=14, rentable=False),
            make_offer(id=15, direct_port_count=0),
            make_offer(id=16, cuda_max_good=12.8),
            make_offer(id=17, driver_version="575.51.02"),
            make_offer(id=18, disk_space=99.9),
            make_offer(id=19, num_gpus=4, cpu_cores_effective=31.0),
            make_offer(id=20, num_gpus=4, cpu_ram=131071),
            make_offer(id=21, pcie_bw=19.9),
            make_offer(id=22, duration=6.0 * 3600 - 1),
            make_offer(id=23, gpu_ram=15999),
            make_offer(id=24, compute_cap=799),
            make_offer(id=25, dlperf=63.99),
            make_offer(id=26, inet_down=499.9),
            make_offer(id=27, inet_up=199.9),
        ]
        selected = zero_vast.select_offers(
            [good_2gpu_5090, *bad_offers, good_4gpu_4090, good_1gpu_a100_low_fp32_flops, good_boundary_1gpu],
            available_budget_usd=50.0,
            estimated_branch_hours=3.0,
            disk_gb=100,
            upload_bytes_cap=1_000_000_000,
            download_bytes_cap=1_000_000_000,
        )
        self.assertEqual([offer["id"] for offer, _ in selected], [1, 4, 3, 2])

    def test_rejects_missing_boolean_or_nonfinite_capability_and_bandwidth_fields(self):
        good = make_offer(id=1, dph_total=1.0)
        for field in ("gpu_ram", "compute_cap", "dlperf", "inet_down", "inet_up"):
            missing = make_offer(id=10, dph_total=0.2)
            del missing[field]
            cases = [("missing", missing)] + [
                (repr(bad_value), make_offer(id=11, dph_total=0.2, **{field: bad_value}))
                for bad_value in (True, "99999", float("nan"), float("inf"), float("-inf"))
            ]
            for label, invalid_offer in cases:
                with self.subTest(field=field, case=label):
                    selected = zero_vast.select_offers(
                        [invalid_offer, good],
                        available_budget_usd=50.0,
                        estimated_branch_hours=3.0,
                        disk_gb=100,
                        upload_bytes_cap=1_000_000_000,
                        download_bytes_cap=1_000_000_000,
                    )
                    self.assertEqual([offer["id"] for offer, _ in selected], [1])

    def test_offer_missing_transfer_price_is_not_selected(self):
        good = make_offer(id=1, dph_total=1.0)
        missing_price = make_offer(id=2, dph_total=0.5)
        del missing_price["inet_down_cost"]
        selected = zero_vast.select_offers(
            [missing_price, good],
            available_budget_usd=50.0,
            estimated_branch_hours=3.0,
            disk_gb=100,
            upload_bytes_cap=1_000_000_000,
            download_bytes_cap=1_000_000_000,
        )
        self.assertEqual([o["id"] for o, _ in selected], [1])


class LifecycleAndSafetyTests(unittest.TestCase):
    def test_auth_failure_returns_false_and_empty_instance_list(self):
        def expired_call(_seconds, *_args, **_kwargs):
            raise vast_common.AuthenticationExpired("401 expired")

        ok, instances = zero_vast.check_auth_and_list_instances(call_fn=expired_call)
        self.assertFalse(ok)
        self.assertEqual(instances, [])

    def test_auth_failure_prevents_rental_and_notifies(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            az, parent = build_mini_alphazero_root(root, cycles=1)
            zero_vast.prepare_parent_reference(alphazero_root=az, parent_run_dir=parent, last_cycle=1)
            branch = mock.Mock(rental={
                "label": "minase-loop-auth-b0001",
                "offer": make_offer(),
                "quote": {"self_stop_hours": 1},
                "transfer": {"upload_bytes_cap": 10_000, "download_bytes_cap": 10_000},
            })
            notifications = []
            records = []
            commands = []

            def expired(args, *_args, **_kwargs):
                commands.append(args)
                raise subprocess.CalledProcessError(1, args, stderr='{"status_code": 401}')

            with (
                mock.patch.object(vast_common, "run_timed", side_effect=expired),
                mock.patch.object(rental.time, "time", return_value=1_000),
                redirect_stderr(io.StringIO()),
            ):
                result = rental.run_branch(
                    repo=REPO_ROOT, root=az, directory=root / "branch", commit=COMMIT,
                    kind={"base_cycles_dir": "cycles-loop-rl3-base", "branch_from": 1, "cycles_per_branch": 2, "disk_gb": 100},
                    branch=branch, harness=Path("/bin/true"), record=records.append,
                    notify=notifications.append, run_deadline=20_000, may_continue=lambda: True,
                )
            self.assertEqual(commands, [["vastai", "show", "instances", "--raw"]])
            self.assertEqual(records, [])
            self.assertEqual(result["completed_cycles"], 0)
            self.assertFalse(result["all_cycles_complete"])
            self.assertEqual(result["actual_cost_usd"], 0)
            self.assertTrue(result["destroyed"])
            self.assertEqual(len(notifications), 1, notifications)
            self.assertIn("authentication", notifications[0].lower())
            self.assertIn("expir", notifications[0].lower())

    def test_first_cycle_projection_holds_only_above_reservation(self):
        # Reserved $6.00 for 10 cycles; setup=$0.40, cycle 1=$0.60 -> projected $6.40 > $6.00 -> hold!
        self.assertTrue(
            zero_vast.exceeds_first_cycle_projection(
                setup_cost_usd=0.40,
                first_cycle_cost_usd=0.60,
                num_cycles=10,
                reserved_usd=6.00,
            )
        )
        # Setup=$0.40, cycle 1=$0.56 -> projected $6.00 <= $6.00 -> continue!
        self.assertFalse(
            zero_vast.exceeds_first_cycle_projection(
                setup_cost_usd=0.40,
                first_cycle_cost_usd=0.56,
                num_cycles=10,
                reserved_usd=6.00,
            )
        )

    def test_transfer_at_cap_succeeds_and_over_cap_leaves_totals_unchanged(self):
        tracker = zero_vast.TransferTracker(upload_bytes_cap=1000, download_bytes_cap=2000)
        tracker.record_upload(600)
        tracker.record_upload(400)
        with self.assertRaisesRegex(zero_vast.TransferCapExceededError, "upload"):
            tracker.record_upload(1)
        self.assertEqual((tracker.uploaded, tracker.downloaded), (1000, 0))
        tracker.record_download(2000)
        with self.assertRaisesRegex(zero_vast.TransferCapExceededError, "download"):
            tracker.record_download(1)
        self.assertEqual((tracker.uploaded, tracker.downloaded), (1000, 2000))

    def test_transfer_journal_load_requires_all_four_nonnegative_integers_within_caps(self):
        with tempfile.TemporaryDirectory() as tmp:
            journal_path = Path(tmp) / "transfers.json"
            for uploaded, downloaded in ((0, 0), (40, 150), (100, 200)):
                with self.subTest(valid=(uploaded, downloaded)):
                    journal_path.write_text(
                        json.dumps(
                            {
                                "upload_bytes_cap": 100,
                                "download_bytes_cap": 200,
                                "uploaded": uploaded,
                                "downloaded": downloaded,
                            }
                        ),
                        encoding="utf-8",
                    )
                    loaded = rental.TransferJournal.load(journal_path)
                    self.assertEqual(
                        (
                            loaded.tracker.upload_bytes_cap,
                            loaded.tracker.download_bytes_cap,
                            loaded.tracker.uploaded,
                            loaded.tracker.downloaded,
                        ),
                        (100, 200, uploaded, downloaded),
                    )

            valid = {
                "upload_bytes_cap": 100,
                "download_bytes_cap": 200,
                "uploaded": 10,
                "downloaded": 20,
            }
            invalid_payloads = [
                ("syntax", "{corrupt-json"),
                *(
                    (f"missing_{key}", json.dumps({k: v for k, v in valid.items() if k != key}))
                    for key in valid
                ),
                ("negative_uploaded", json.dumps({**valid, "uploaded": -1})),
                ("negative_downloaded", json.dumps({**valid, "downloaded": -1})),
                ("negative_upload_cap", json.dumps({**valid, "upload_bytes_cap": -1, "uploaded": 0})),
                ("negative_download_cap", json.dumps({**valid, "download_bytes_cap": -1, "downloaded": 0})),
                ("uploaded_over_cap", json.dumps({**valid, "uploaded": 101})),
                ("downloaded_over_cap", json.dumps({**valid, "downloaded": 201})),
                ("root_list", "[]"),
                ("root_null", "null"),
                ("extra_field", json.dumps({**valid, "extra": 0})),
                ("bool_cap", json.dumps({**valid, "upload_bytes_cap": True, "uploaded": 0})),
                ("bool_total", json.dumps({**valid, "downloaded": False})),
                ("float_total", json.dumps({**valid, "uploaded": 0.0})),
                ("string_total", json.dumps({**valid, "downloaded": "0"})),
                ("null_total", json.dumps({**valid, "uploaded": None})),
            ]
            for label, payload in invalid_payloads:
                with self.subTest(invalid=label):
                    journal_path.write_text(payload, encoding="utf-8")
                    with self.assertRaises(ValueError):
                        rental.TransferJournal.load(journal_path)

            for bad_kwargs in (
                {"upload_bytes_cap": True, "download_bytes_cap": 10},
                {"upload_bytes_cap": 10, "download_bytes_cap": 10, "uploaded": False},
                {"upload_bytes_cap": 10, "download_bytes_cap": 10, "uploaded": -1},
                {"upload_bytes_cap": 10, "download_bytes_cap": 10, "downloaded": 11},
            ):
                with self.subTest(direct_tracker=bad_kwargs):
                    with self.assertRaises(ValueError):
                        zero_vast.TransferTracker(**bad_kwargs)

    def test_reconcile_labeled_instances_salvages_destroys_and_notifies_on_destroy_failure(self):
        instances = [
            {"id": 77, "label": "minase-loop-runA-b0001"},
            {"id": 88, "label": "unrelated-instance"},
        ]
        for failure, expected_ids, expected_copies in (
            (None, {88}, {77}),
            ("recover", {77, 88}, set()),
            ("delete", {77, 88}, {77}),
        ):
            with self.subTest(failure=failure):
                live_ids = {77, 88}
                recovered = set()
                notifications = []

                def recover(instance):
                    if failure == "recover":
                        raise ValueError("checksum mismatch")
                    if instance["id"] in live_ids:
                        recovered.add(instance["id"])

                def destroy(instance_id):
                    if failure == "delete":
                        raise vast_common.AuthenticationExpired("2FA required")
                    live_ids.remove(instance_id)

                outcome = zero_vast.reconcile_run_instances(
                    run_name="runA", instances=instances, salvage_fn=recover,
                    destroy_fn=destroy, notify_fn=notifications.append,
                )
                self.assertEqual(recovered, expected_copies)
                self.assertEqual(live_ids, expected_ids)
                self.assertEqual(outcome.remaining_ids, (77,) if failure else ())
                self.assertEqual(outcome.all_destroyed, failure is None)
                self.assertEqual(len(notifications), int(failure is not None))
                self.assertEqual([msg.split(":")[0] for msg in notifications],
                                 ["Vast instance 77"] if failure else [])

    def test_check_outputs_runs_when_deployed_to_shallow_directory(self):
        # On Vast, check_outputs.py runs at /workspace/check_outputs.py (only 2 parent levels).
        shallow_dir = Path(self.enterContext(tempfile.TemporaryDirectory(dir="/tmp", prefix="minase-check-")))
        deployed = self.enterContext(tempfile.NamedTemporaryFile(dir="/tmp", suffix=".py"))
        deployed.write((REPO_ROOT / "scripts/vast/zero/check_outputs.py").read_bytes())
        deployed.flush()

        src = shallow_dir / "src"
        (src / "target/release").mkdir(parents=True)
        (src / "tools/train/zero").mkdir(parents=True)
        fake_minase = src / "target/release/minase"
        fake_minase.write_text("#!/usr/bin/env python3\nprint('info string end')\n", encoding="utf-8")
        fake_minase.chmod(fake_minase.stat().st_mode | stat.S_IXUSR)
        (src / "tools/train/zero/nn_compare.py").write_text(
            "print('{}')\n",
            encoding="utf-8",
        )
        net = shallow_dir / "model.onnx"
        net.write_bytes(b"onnx")
        ref = shallow_dir / "pytorch.json"
        ref.write_text('{"positions": 1}\n', encoding="utf-8")
        out_dir = shallow_dir / "out"

        proc = subprocess.run(
            [
                sys.executable,
                deployed.name,
                "--source-root",
                str(src),
                "--net",
                str(net),
                "--reference",
                str(ref),
                "--out",
                str(out_dir),
                "--nn-cp-per-logit",
                "1072.65",
            ],
            env={**os.environ, "ORT_DYLIB_PATH": "/tmp/libonnxruntime.so"},
            capture_output=True,
            text=True,
            timeout=30,
        )
        self.assertEqual(proc.returncode, 0, proc.stderr)
        self.assertTrue((out_dir / "summary.json").is_file())

    def run_network_check(self, *, rejected_candidate=None):
        from scripts.vast.zero import check_outputs

        root = Path(self.enterContext(tempfile.TemporaryDirectory()))
        net, ref, out_dir = root / "net.onnx", root / "pytorch.json", root / "out"
        args = SimpleNamespace(source_root=root, net=net, reference=ref, out=out_dir, nn_cp_per_logit="1072.65")
        engines = []

        def run(command, *, stdout, **kwargs):
            exit_code = 0
            if command[0] == str(root / "target/release/minase"):
                engines.append(command[1:])
                commands = kwargs["input"].splitlines()
                _, path = next(line.split("nn-eval out ", 1) for line in commands if line.startswith("nn-eval out "))
                Path(path).write_text("\n".join(commands))
                print("info string end", file=stdout)
            else:
                json.dump(command[3:], stdout)
                candidate = Path(command[command.index("--candidate") + 1])
                exit_code = int(candidate.name == rejected_candidate)
            return subprocess.CompletedProcess(command, exit_code)

        with (
            mock.patch.dict(os.environ, {"ORT_DYLIB_PATH": "/offline/libonnxruntime.so"}),
            mock.patch.object(subprocess, "run", side_effect=run),
            redirect_stdout(io.StringIO()),
        ):
            status = check_outputs.check_outputs(args)
        return status, args, engines

    def test_check_outputs_selects_distinct_usi_batches_and_backend_comparisons(self):
        status, args, engines = self.run_network_check()
        self.assertEqual(status, 0)
        net, ref, out_dir = args.net, args.reference, args.out
        self.assertEqual(engines, [["--protocol", "usi", "--search", "mcts"]] * 6)
        summary = json.loads((out_dir / "summary.json").read_text(encoding="utf-8"))
        self.assertCountEqual(
            [(row["backend"], row["batch"], row["exit_code"]) for row in summary["results"]],
            [("cpu", 1, 0), ("cpu", 7, 0), ("cpu", 256, 0),
             ("tensorrt", 1, 0), ("tensorrt", 7, 0), ("tensorrt", 256, 0)],
        )
        for backend, label, policy, tolerance in (
            ("cpu", "cpu", "fp16-logits", 1e-4),
            ("tensorrt", "trt", "probabilities", 5e-2),
        ):
            for batch in (1, 7, 256):
                with self.subTest(backend=backend, batch=batch):
                    name = f"{label}-b{batch}"
                    candidate = out_dir / f"{name}.json"
                    options = [
                        f"setoption name NnModel value {net}",
                        "setoption name RuleSet value lishogi",
                        "setoption name NnCpPerLogit value 1072.65",
                        f"setoption name NnBackend value {backend}",
                        f"setoption name NnBatchSize value {batch}",
                    ]
                    if backend == "tensorrt":
                        options.append(f"setoption name NnCacheDir value {out_dir / 'trt-cache'}")
                    commands = candidate.read_text().splitlines()
                    self.assertEqual(commands[:1], ["usi"])
                    self.assertCountEqual(commands[1:-3], options)
                    self.assertEqual(commands[-3:], ["isready", f"nn-eval out {candidate}", "quit"])
                    argv = json.loads((out_dir / f"{name}.compare.json").read_text())
                    self.assertEqual(len(argv), 10)
                    flags = dict(zip(argv[::2], argv[1::2]))
                    self.assertEqual(flags["--reference"], str(ref))
                    self.assertEqual(flags["--candidate"], str(candidate))
                    self.assertEqual(flags["--policy"], policy)
                    self.assertEqual(float(flags["--policy-tolerance"]), tolerance)
                    self.assertEqual(float(flags["--value-tolerance"]), tolerance)

    def test_check_outputs_fails_when_one_comparison_rejects_the_candidate(self):
        status, args, _ = self.run_network_check(rejected_candidate="trt-b7.json")

        self.assertEqual(status, 1)
        summary = json.loads((args.out / "summary.json").read_text(encoding="utf-8"))
        rejected = [(row["backend"], row["batch"], row["exit_code"])
                    for row in summary["results"] if row["exit_code"] != 0]
        self.assertEqual(rejected, [("tensorrt", 7, 1)])

    def test_offer_query_pairs_storage_and_price_sort_with_their_values(self):
        # Vast rejects the GPU-count syntax 'in [1,2,4]'.
        requests = []

        def fake_call(_timeout, *args):
            requests.append(args)
            return "[]"

        with mock.patch.object(vast_common, "call", side_effect=fake_call):
            self.assertEqual(rental.list_offers(disk_gb=120), [])
        self.assertEqual(len(requests), 1)
        args = requests[0]
        self.assertEqual(len(args), 12)
        self.assertEqual(args[:2], ("search", "offers"))
        self.assertCountEqual(args[2].split(), (
            "reliability>0.98", "verified=true", "rentable=true", "direct_port_count>=1",
            "cuda_vers>=13.0", "pcie_bw>=20", "num_gpus<=4", "cpu_cores_effective>=8",
            "cpu_ram>=32", "disk_space>=120", "gpu_ram>=16", "compute_cap>=800", "dlperf>=64",
            "inet_down>=500", "inet_up>=200",
        ))
        options = args[3:]
        self.assertEqual(options.count("--raw"), 1)
        for flag, value in (("--storage", "120"), ("-o", "dph"), ("--type", "on-demand"), ("--limit", "200")):
            with self.subTest(flag=flag):
                self.assertIn(flag, options)
                index = options.index(flag)
                self.assertEqual(options[index:index + 2], (flag, value))

    def test_run_label_rejects_a_different_run_with_the_same_prefix(self):
        self.assertTrue(zero_vast.is_run_instance_label("minase-loop-a-control-1", "a"))
        self.assertTrue(zero_vast.is_run_instance_label("minase-loop-a-b0001", "a"))
        self.assertFalse(zero_vast.is_run_instance_label("minase-loop-a-b-control-1", "a"))
        self.assertFalse(zero_vast.is_run_instance_label("minase-loop-a-b-b0001", "a"))

    def test_actual_cost_charges_running_and_stopped_intervals_at_their_rates(self):
        offer = make_offer(dph_total=2.0, storage_cost=0.36)  # Stopped disk: $0.05/h.
        # Billing ends after 11 hours. A stop after the first hour leaves 10 hours of disk charges.
        for stopped_at, expected in ((None, 22.25), (4600.0, 2.75)):
            with self.subTest(stopped_at=stopped_at):
                cost = zero_vast.compute_actual_vast_cost(
                    offer, started=1000.0, stopped_at=stopped_at, destroyed_at=40600.0,
                    disk_gb=100, transfer_cost_usd=0.25,
                )
                self.assertAlmostEqual(cost, expected, places=12)

    def test_cycle_worker_suppresses_intermediate_checkpoint_polls_and_returns_75_on_cap_exceeded(self):
        from scripts.vast.zero import cycle_worker

        with tempfile.TemporaryDirectory(prefix="minase-cycle-worker-") as tmp:
            root = Path(tmp)
            journal_path = root / "transfers.json"
            journal = rental.TransferJournal(
                journal_path,
                zero_vast.TransferTracker(upload_bytes_cap=100, download_bytes_cap=500),
            )
            journal.save()

            observations = []
            intermediate_checkpoint_queries = []
            checkpoint = "b/cycle-0101/train/checkpoint.pt"
            other_checkpoint = "b/cycle-0100/train/checkpoint.pt"
            training_log = "b/cycle-0101/train.log"
            output = root / "ckpt.pt"

            class FakeBaseRemote:
                def __init__(self, _trace):
                    self.wait_states = ["running", 0]
                    self.training_state = None

                def wait(self, _stem, _watch, _known, _seconds):
                    self.training_state = self.wait_states.pop(0)
                    return self.training_state, []

                def exists(self, relative):
                    if self.training_state == "running" and relative == checkpoint:
                        intermediate_checkpoint_queries.append(relative)
                    return True

                def size(self, _relative):
                    return 600  # exceeds download_bytes_cap=500!

                def download(self, _relative, target, _timeout):
                    target.write_bytes(b"x" * 600)

            class FakeRunner:
                def __init__(self, _opts, remote):
                    self.remote = remote

                def run(self):
                    observations.append(self.remote.exists(checkpoint))
                    state, _ = self.remote.wait("b/cycle-0101/train", None, frozenset(), 60)
                    observations.append((state, self.remote.exists(checkpoint),
                                         self.remote.exists(other_checkpoint), self.remote.exists(training_log)))
                    state, _ = self.remote.wait("b/cycle-0101/train", None, frozenset(), 60)
                    observations.append((state, self.remote.exists(checkpoint)))
                    self.remote.download(checkpoint, output, 60)

            fake_module = type(sys)("minase_zero.runner")
            fake_module.Options = lambda **kw: kw
            fake_module.Remote = FakeBaseRemote
            fake_module.Runner = FakeRunner
            fake_module.add_arguments = lambda p: p.add_argument("--dummy", default="1")
            pkg_module = type(sys)("minase_zero")
            pkg_module.runner = fake_module

            with (
                mock.patch.dict(sys.modules, {"minase_zero": pkg_module, "minase_zero.runner": fake_module}),
                mock.patch.object(sys, "argv", ["cycle_worker", "--transfer-journal", str(journal_path)]),
            ):
                rc = cycle_worker.main()
            self.assertEqual(rc, 75)
            self.assertEqual(observations, [True, ("running", False, True, True), (0, True)])
            self.assertEqual(intermediate_checkpoint_queries, [])
            self.assertFalse(output.exists())
            self.assertEqual(rental.TransferJournal.load(journal_path).tracker.downloaded, 0)

    def test_cycle_worker_charges_each_rsync_retry_and_exits_75_before_unfunded_retry(self):
        from scripts.vast.zero import cycle_worker

        with tempfile.TemporaryDirectory(prefix="minase-cycle-worker-retry-") as tmp:
            root = Path(tmp)
            checkpoint = "b/cycle-0106/train/.checkpoint.pt.snapshot"
            target_file = root / "ckpt.pt"

            def run_case(file_size: int, outcomes: list):
                journal_path = root / f"transfers-{file_size}.json"
                rental.TransferJournal(
                    journal_path, zero_vast.TransferTracker(upload_bytes_cap=100, download_bytes_cap=500)
                ).save()
                attempts = []
                sleeps = []

                def fake_subprocess_run(argv, **_kwargs):
                    outcome = outcomes[len(attempts)]
                    attempts.append(argv[0])
                    if isinstance(outcome, BaseException):
                        raise outcome
                    return subprocess.CompletedProcess(argv, 0, outcome, "")

                class FakeRetryBaseRemote:
                    def __init__(self, _trace):
                        pass

                    def _before_retry(self, argv):
                        pass

                    def size(self, _relative):
                        return file_size

                    def _call(self, argv, timeout, input_text=None):
                        for attempt in range(6):
                            try:
                                return subprocess.run(
                                    argv, check=True, capture_output=True, text=True, timeout=timeout
                                ).stdout
                            except subprocess.TimeoutExpired as error:
                                if argv[0] != "rsync" or attempt == 5:
                                    raise RuntimeError("rsync timed out") from error
                                self._before_retry(argv)
                                sleeps.append(30)
                        raise AssertionError("unreachable")

                    def download(self, relative, target, timeout):
                        self._call(["rsync", "-a", "-s", "--", relative, str(target)], timeout)

                class FakeRunnerDownload:
                    def __init__(self, _opts, remote):
                        self.remote = remote

                    def run(self):
                        self.remote.download(checkpoint, target_file, 320)

                fake_module = type(sys)("minase_zero.runner")
                fake_module.Options = lambda **kw: kw
                fake_module.Remote = FakeRetryBaseRemote
                fake_module.Runner = FakeRunnerDownload
                fake_module.add_arguments = lambda p: p.add_argument("--dummy", default="1")
                pkg_module = type(sys)("minase_zero")
                pkg_module.runner = fake_module

                with (
                    mock.patch.dict(sys.modules, {"minase_zero": pkg_module, "minase_zero.runner": fake_module}),
                    mock.patch.object(sys, "argv", ["cycle_worker", "--transfer-journal", str(journal_path)]),
                    mock.patch.object(subprocess, "run", side_effect=fake_subprocess_run),
                ):
                    rc = cycle_worker.main()
                return rc, attempts, sleeps, rental.TransferJournal.load(journal_path).tracker.downloaded

            # Case 1: Retry fits within download_bytes_cap (200 + 200 <= 500) -> succeeds with 400 recorded.
            rc_ok, attempts_ok, sleeps_ok, dl_ok = run_case(
                200, [subprocess.TimeoutExpired(["rsync"], 320), ""]
            )
            self.assertEqual(rc_ok, 0)
            self.assertEqual(attempts_ok, ["rsync", "rsync"])
            self.assertEqual(sleeps_ok, [30])
            self.assertEqual(dl_ok, 400)

            # Case 2: Retry exceeds download_bytes_cap (300 + 300 > 500) -> exits 75 before 2nd rsync or sleep.
            rc_cap, attempts_cap, sleeps_cap, dl_cap = run_case(
                300, [subprocess.TimeoutExpired(["rsync"], 320), ""]
            )
            self.assertEqual(rc_cap, 75)
            self.assertEqual(attempts_cap, ["rsync"])
            self.assertEqual(sleeps_cap, [])
            self.assertEqual(dl_cap, 300)

    def test_completed_branch_cycles_and_resume_transfer_estimate_validate_contiguous_artifacts(self):
        with tempfile.TemporaryDirectory(prefix="minase-branch-resume-") as tmp:
            az, parent = build_mini_alphazero_root(Path(tmp), cycles=2)
            zero_vast.prepare_parent_reference(alphazero_root=az, parent_run_dir=parent, last_cycle=2)
            label = "minase-loop-run-02-control-2"
            settings = {
                "lr": 0.02, "nn_cp_per_logit": 1072.65, "batch_size": 1024, "micro_batch_size": 256,
                "lr_schedule": "constant", "sample_multiplier": 2, "weight_decay_targets": "all",
                "replay_buffer_games": 120,
            }
            gen_offset = 5_000_000
            train_seed_base = 2_000_000
            base_parent_sha = hashlib.sha256(
                (az / "cycles-loop-rl3-base/cycle-0002/train/model.onnx").read_bytes()
            ).hexdigest()

            def check_completed(**overrides):
                kwargs = dict(
                    first_cycle=3, cycles_per_branch=3, expected_commit=COMMIT,
                    expected_base_cycles_dir="cycles-loop-rl3-base", expected_branch_from=2,
                    expected_generation_seed_offset=gen_offset, expected_train_seed_base=train_seed_base,
                    expected_settings=settings,
                ) | overrides
                return zero_vast.completed_branch_cycles(az, label, **kwargs)

            # 0 completed when neither ledger exists; fails if sessions ledger exists alone!
            self.assertEqual(check_completed(), 0)
            (az / f"{label}-sessions.jsonl").write_text(json.dumps({"cycle": 3}) + "\n", encoding="utf-8")
            with self.assertRaises(ValueError):
                check_completed()
            (az / f"{label}-sessions.jsonl").unlink()

            def make_cycle_record(cycle: int, prev_net_sha: str, net_bytes: bytes):
                net_sha = hashlib.sha256(net_bytes).hexdigest()
                return {
                    **settings, "cycle": cycle, "cycles_dir": label, "base_cycles_dir": "cycles-loop-rl3-base",
                    "branch_from": 2, "generation_commit": COMMIT, "trainer_commit": COMMIT,
                    "generation_seed_offset": gen_offset,
                    "generation": {"seed": cycle * 10**9 + gen_offset, "network_sha256": prev_net_sha},
                    "network_sha256": net_sha,
                    "machine": {"kind": "vast", "vast_instance": 100},
                }

            def write_completed_cycle(cycle: int, prev_net_sha: str, *, with_checkpoint: bool = True):
                cdir = az / label / f"cycle-{cycle:04d}"
                (cdir / "selfplay").mkdir(parents=True, exist_ok=True)
                (cdir / "train").mkdir(parents=True, exist_ok=True)
                (cdir / "check").mkdir(parents=True, exist_ok=True)
                (cdir / "selfplay/chunk-00000.mnsd").write_bytes(f"c{cycle}-mnsd".encode() * 40)
                (cdir / "selfplay/chunk-00000.json").write_text('{"chunk": 0}\n', encoding="utf-8")
                (cdir / "selfplay/config.json").write_text('{"games": 50}\n', encoding="utf-8")
                (cdir / "selfplay/summary.json").write_text(
                    json.dumps({"games": 50, "chunks": 1, "training_positions": 2500,
                                "target_positions": 2500, "training_files": ["chunk-00000.mnsd"]}) + "\n",
                    encoding="utf-8",
                )
                net_bytes = f"onnx-{cycle}".encode() * 30
                net_sha = hashlib.sha256(net_bytes).hexdigest()
                (cdir / "train/model.onnx").write_bytes(net_bytes)
                if with_checkpoint:
                    (cdir / "train/checkpoint.pt").write_bytes(b"ckpt" * 50)
                (cdir / "train/summary.json").write_text(
                    json.dumps({"cycle": cycle, "network_sha256": net_sha,
                                "config": {"seed": train_seed_base + cycle}}) + "\n",
                    encoding="utf-8",
                )
                (cdir / "check/pytorch.json").write_text('{"positions": 16}\n', encoding="utf-8")
                net_pub = az / "nets" / label / f"cycle-{cycle:04d}.onnx"
                net_pub.parent.mkdir(parents=True, exist_ok=True)
                net_pub.write_bytes(net_bytes)
                return make_cycle_record(cycle, prev_net_sha, net_bytes)

            rec3 = write_completed_cycle(3, base_parent_sha, with_checkpoint=True)
            (az / f"{label}.jsonl").write_text(json.dumps(rec3) + "\n", encoding="utf-8")
            (az / f"{label}-sessions.jsonl").write_text(json.dumps({"cycle": 3}) + "\n", encoding="utf-8")
            self.assertEqual(check_completed(), 1)

            # Extra cycle 4 in -sessions.jsonl not in .jsonl must fail fast before renting!
            (az / f"{label}-sessions.jsonl").write_text(
                json.dumps({"cycle": 3}) + "\n" + json.dumps({"cycle": 4}) + "\n", encoding="utf-8"
            )
            with self.assertRaises(ValueError):
                check_completed()
            (az / f"{label}-sessions.jsonl").write_text(json.dumps({"cycle": 3}) + "\n", encoding="utf-8")

            # Provenance / digest mismatches must fail fast!
            with self.assertRaises(ValueError):
                check_completed(expected_commit="f" * 40)
            with self.assertRaises(ValueError):
                check_completed(expected_generation_seed_offset=9_000_000)
            with self.assertRaises(ValueError):
                check_completed(expected_settings={**settings, "lr": 0.05})
            orig_pub3 = (az / "nets" / label / "cycle-0003.onnx").read_bytes()
            (az / "nets" / label / "cycle-0003.onnx").write_bytes(b"tampered")
            with self.assertRaises(ValueError):
                check_completed()
            (az / "nets" / label / "cycle-0003.onnx").write_bytes(orig_pub3)

            # Stale dot-prefixed temp files/dirs under cycle-0003/train must NOT inflate download estimate,
            # while pre-completed selfplay + mid-cycle checkpoint on start_cycle (cycle 4) and branch-uploaded
            # files ARE included in upload and stopped-instance recovery download cap!
            stale_dir = az / label / "cycle-0003/train/.checkpoint.pt-stale"
            stale_dir.mkdir(parents=True)
            (stale_dir / "checkpoint.pt").write_bytes(b"x" * 10_000)
            (az / label / "cycle-0003/train/.checkpoint.pt.tmp").write_bytes(b"y" * 10_000)

            c4_sp = az / label / "cycle-0004/selfplay"
            c4_sp.mkdir(parents=True)
            (c4_sp / "chunk-00000.mnsd").write_bytes(b"c4-pre-selfplay" * 30)
            (c4_sp / "chunk-00000.json").write_text('{"chunk": 0}\n', encoding="utf-8")
            (c4_sp / "summary.json").write_text(
                json.dumps({"games": 50, "chunks": 1, "training_positions": 2500,
                            "target_positions": 2500, "training_files": ["chunk-00000.mnsd"]}) + "\n",
                encoding="utf-8",
            )
            c4_tr = az / label / "cycle-0004/train"
            c4_tr.mkdir(parents=True)
            (c4_tr / "checkpoint.pt").write_bytes(b"c4-mid-ckpt" * 40)

            replay_files = zero_vast.branch_replay_upload_files(
                az, base_cycles_dir="cycles-loop-rl3-base", cycles_dir=label,
                branch_from=2, start_cycle=4, replay_buffer_games=120,
            )
            self.assertIn(c4_sp / "chunk-00000.mnsd", replay_files)
            self.assertIn(az / label / "cycle-0003/selfplay/chunk-00000.mnsd", replay_files)

            est_resumed = zero_vast.estimate_transfer_bytes(
                alphazero_root=az, base_cycles_dir="cycles-loop-rl3-base", branch_from=2,
                num_cycles=3, replay_buffer_games=120, commit=COMMIT,
                cycles_dir=label, completed_cycles=1,
            )
            c3_dir = az / label / "cycle-0003"
            c3_download = sum(
                p.stat().st_size for sub in ("selfplay", "train", "check")
                for p in (c3_dir / sub).rglob("*")
                if p.is_file() and not any(part.startswith(".") for part in p.relative_to(c3_dir).parts)
            )
            branch_uploaded = (
                (c4_sp / "chunk-00000.mnsd").stat().st_size
                + (c3_dir / "selfplay/chunk-00000.mnsd").stat().st_size
                + (c3_dir / "train/checkpoint.pt").stat().st_size
                + (c3_dir / "train/model.onnx").stat().st_size
                + (c3_dir / "check/pytorch.json").stat().st_size
                + (c4_tr / "checkpoint.pt").stat().st_size
            )
            self.assertEqual(est_resumed.download_bytes_cap, 2 * (c3_download * 2 + branch_uploaded))

            # Missing checkpoint on last completed cycle when cycles remain must fail fast with ValueError.
            (az / label / "cycle-0003/train/checkpoint.pt").unlink()
            with self.assertRaises(ValueError):
                check_completed()
            (az / label / "cycle-0003/train/checkpoint.pt").write_bytes(b"ckpt" * 50)

            # Non-contiguous cycle gap (3 and 5 recorded without 4) must fail fast with ValueError.
            rec5 = write_completed_cycle(5, rec3["network_sha256"], with_checkpoint=True)
            (az / f"{label}.jsonl").write_text(
                json.dumps(rec3) + "\n" + json.dumps(rec5) + "\n",
                encoding="utf-8",
            )
            (az / f"{label}-sessions.jsonl").write_text(
                json.dumps({"cycle": 3}) + "\n" + json.dumps({"cycle": 5}) + "\n",
                encoding="utf-8",
            )
            with self.assertRaises(ValueError):
                check_completed()

    def test_source_archive_contains_requested_revision_not_head(self):
        import tarfile

        with tempfile.TemporaryDirectory(prefix="minase-src-archive-") as tmp:
            root = Path(tmp)
            repo = root / "repo"
            repo.mkdir()
            git_env = {
                **{key: value for key, value in os.environ.items() if not key.startswith("GIT_")},
                "GIT_CONFIG_GLOBAL": "/dev/null",
                "GIT_CONFIG_NOSYSTEM": "1",
                "GIT_AUTHOR_NAME": "Test",
                "GIT_AUTHOR_EMAIL": "test@example.com",
                "GIT_COMMITTER_NAME": "Test",
                "GIT_COMMITTER_EMAIL": "test@example.com",
            }

            def git(*args):
                return subprocess.run(["git", "-C", str(repo), *args], check=True,
                                      capture_output=True, text=True).stdout.strip()

            az = root / "az"
            az.mkdir()
            with mock.patch.dict(os.environ, git_env, clear=True):
                git("init", "-b", "master", "--object-format=sha1")
                (repo / "README.txt").write_bytes(b"hello source archive\n")
                git("add", "README.txt")
                git("commit", "-m", "first revision")
                revision = git("rev-parse", "HEAD")
                (repo / "README.txt").write_bytes(b"new content at HEAD\n")
                git("commit", "-am", "second revision")

                created = zero_vast.ensure_source_archive(repo_root=repo, alphazero_root=az, commit=revision)
                self.assertEqual(created, az / "src" / f"minase-{revision}.tar")
                with tarfile.open(created, "r") as archive:
                    self.assertIn("README.txt", archive.getnames())
                    self.assertEqual(archive.extractfile("README.txt").read(), b"hello source archive\n")

                missing = "f" * 40
                with self.assertRaisesRegex(ValueError, "git archive"):
                    zero_vast.ensure_source_archive(repo_root=repo, alphazero_root=az, commit=missing)
                self.assertFalse((az / "src" / f"minase-{missing}.tar").exists())
                self.assertEqual(list((az / "src").glob(".minase-*")), [])

    def test_source_archive_preserves_existing_file(self):
        root = Path(self.enterContext(tempfile.TemporaryDirectory()))
        (root / "src").mkdir()
        archive = root / "src" / f"minase-{COMMIT}.tar"
        archive.write_bytes(b"sentinel-existing-archive")

        def regenerate(args, **_kwargs):
            Path(args[args.index("-o") + 1]).write_bytes(b"replacement")
            return subprocess.CompletedProcess(args, 0)

        with mock.patch.object(zero_vast.subprocess, "run", side_effect=regenerate):
            actual = zero_vast.ensure_source_archive(repo_root=root, alphazero_root=root, commit=COMMIT)
        self.assertEqual(actual, archive)
        self.assertEqual(archive.read_bytes(), b"sentinel-existing-archive")

    def test_source_archive_rejects_invalid_commit_and_unsafe_paths(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = repo = Path(tmp)
            az = root / "az"
            az.mkdir()
            (az / "src").mkdir()
            expected_path = az / "src" / f"minase-{COMMIT}.tar"
            expected_path.write_bytes(b"existing archive")
            for bad_commit in ("HEAD", "../etc/passwd", COMMIT[:39], COMMIT.upper()):
                with self.subTest(bad_commit=bad_commit), mock.patch.object(zero_vast.subprocess, "run") as git_run:
                    with self.assertRaises(ValueError):
                        zero_vast.ensure_source_archive(repo_root=repo, alphazero_root=az, commit=bad_commit)
                    git_run.assert_not_called()

            empty_commit = "e" * 40
            (az / "src" / f"minase-{empty_commit}.tar").write_bytes(b"")
            with self.assertRaises(ValueError):
                zero_vast.ensure_source_archive(repo_root=repo, alphazero_root=az, commit=empty_commit)

            sym_commit = "d" * 40
            (az / "src" / f"minase-{sym_commit}.tar").symlink_to(expected_path)
            with self.assertRaises(ValueError):
                zero_vast.ensure_source_archive(repo_root=repo, alphazero_root=az, commit=sym_commit)

            dangling_commit = "c" * 40
            (az / "src" / f"minase-{dangling_commit}.tar").symlink_to(az / "src" / "does-not-exist.tar")
            with self.assertRaises(ValueError):
                zero_vast.ensure_source_archive(repo_root=repo, alphazero_root=az, commit=dangling_commit)

            az_symlink = root / "az-link"
            az_symlink.symlink_to(az)
            with self.assertRaises(ValueError):
                zero_vast.ensure_source_archive(repo_root=repo, alphazero_root=az_symlink, commit=COMMIT)

            az_bad_src = root / "az-bad-src"
            az_bad_src.mkdir()
            (az_bad_src / "src").symlink_to(az / "src")
            with self.assertRaises(ValueError):
                zero_vast.ensure_source_archive(repo_root=repo, alphazero_root=az_bad_src, commit=COMMIT)


class RentalBranchTests(unittest.TestCase):
    def setUp(self):
        self.root = Path(self.enterContext(tempfile.TemporaryDirectory()))
        self.az, parent = build_mini_alphazero_root(self.root, cycles=1)
        zero_vast.prepare_parent_reference(alphazero_root=self.az, parent_run_dir=parent, last_cycle=1)
        self.directory = self.root / "branch"
        self.label = "minase-loop-r1-b0001"
        self.instance = 555
        self.now = 1_000
        self.events = []
        self.records = []
        self.notifications = []
        self.cycles = []
        self.salvage_calls = 0
        self.replay_hook = None
        self.recovered = self.directory / "salvage/result"
        self.recovery_error = None
        self.kind = dict(base_cycles_dir="cycles-loop-rl3-base", branch_from=1,
                         cycles_per_branch=2, estimated_branch_hours=3, disk_gb=100)
        self.branch = SimpleNamespace(
            generation_seed_offset=20_000_000, train_seed_base=1_000_000,
            settings=dict(replay_buffer_games=100, nn_cp_per_logit=1072.65,
                          batch_size=1024, micro_batch_size=256),
            rental=dict(label=self.label,
                        offer=make_offer(dph_total=1, inet_down_cost=1, inet_up_cost=1),
                        quote=dict(self_stop_hours=5.5, total_usd=10, transfer_cap_usd=0.25),
                        transfer=dict(upload_bytes_cap=125_000_000, download_bytes_cap=125_000_000)),
        )
        remote_case = self

        class Remote:
            def __init__(self, _host, _port, journal):
                self.journal = journal

            def shell(self, _command, **_kwargs):
                return ""

            def upload(self, paths, _destination, **_kwargs):
                self.journal.record("upload", sum(path.stat().st_size for path in paths))

            def upload_replay(self, _root, paths, **_kwargs):
                self.journal.record("upload", sum(path.stat().st_size for path in paths))
                remote_case.events.append("replay uploaded")
                if remote_case.replay_hook is not None:
                    remote_case.replay_hook()

            def salvage(self, _root, destination, _label):
                remote_case.salvage_calls += 1
                if remote_case.recovery_error is not None:
                    raise remote_case.recovery_error
                data = b"retained output"
                self.journal.record("download", len(data))
                destination.mkdir()
                (destination / "result").write_bytes(data)
                remote_case.events.append("salvaged")

        for module, name, replacement in (
            (zero_vast, "check_auth_and_list_instances", lambda: (True, [])),
            (rental.time, "time", lambda: self.now),
            (vast_common, "wait_running", mock.Mock()),
            (vast_common, "ssh_address", lambda *_: ("127.0.0.1", 2222)),
            (vast_common, "wait_ssh", mock.Mock()),
            (vast_common, "instance", lambda *_: {"end_date": 100_000, "actual_status": "running"}),
            (vast_common, "stop", lambda instance: self.events.append(("stop", instance))),
            (vast_common, "destroy", lambda instance: self.events.append(("destroy", instance))),
            (rental, "Remote", Remote),
        ):
            self.enterContext(mock.patch.object(module, name, replacement))
        self.create = self.enterContext(mock.patch.object(vast_common, "create", return_value=self.instance))
        self.worker = self.enterContext(mock.patch.object(rental.subprocess, "run", side_effect=self.complete_cycle))

    def complete_cycle(self, command, **_kwargs):
        cycle = int(command[command.index("--first-cycle") + 1])
        self.cycles.append(cycle)
        self.now += 3600
        output = self.az / self.label / f"cycle-{cycle:04d}"
        for name in ("train/model.onnx", "train/summary.json", "check/pytorch.json", "selfplay/summary.json"):
            path = output / name
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_bytes(b"artifact")
        with (self.az / f"{self.label}.jsonl").open("a") as ledger:
            ledger.write(json.dumps(dict(cycle=cycle, machine=dict(vast_instance=self.instance))) + "\n")
        return subprocess.CompletedProcess(command, 0)

    def run_branch(self, *, notify=None, may_continue=None):
        return rental.run_branch(
            repo=REPO_ROOT, root=self.az, directory=self.directory, commit=COMMIT,
            kind=self.kind, branch=self.branch, harness=Path("/bin/true"),
            record=lambda info: self.records.append(info.copy()),
            notify=self.notifications.append if notify is None else notify,
            run_deadline=100_000,
            may_continue=(lambda: True) if may_continue is None else may_continue,
        )

    def test_missing_offer_leaves_no_rental_charge(self):
        self.create.side_effect = vast_common.VastError("no_such_ask")
        result = self.run_branch()
        self.assertTrue(result["destroyed"])
        self.assertEqual(result["actual_cost_usd"], 0)
        self.assertTrue(result.get("transient_create_failure"))
        self.assertEqual(self.events, [])
        self.worker.assert_not_called()

    def test_wait_running_boot_failure_cleanup_does_not_notify_or_hang_on_stop(self):
        # When wait_running destroys a non-booting instance, finally's stop/destroy must confirm
        # disappearance immediately without spinning 10 minutes or notifying (which disables Vast).
        responses = [
            json.dumps([{"id": self.instance, "label": self.label, "actual_status": "offline", "intended_status": "running"}]),
            f"destroying instance {self.instance}.\n",
            "[]",
            f"Failed with error 404: Instance {self.instance} not found.\n",
            "[]",
            f"Failed with error 404: Instance {self.instance} not found.\n",
            "[]",
        ]
        calls = []

        def fake_call(_seconds, *args, **_kwargs):
            calls.append(args)
            return responses.pop(0)

        now = [0.0]

        def advance_sleep(seconds):
            now[0] += seconds

        with (
            redirect_stderr(io.StringIO()),
            mock.patch.object(vast_common, "wait_running", _ORIG_VAST_COMMON["wait_running"]),
            mock.patch.object(vast_common, "stop", _ORIG_VAST_COMMON["stop"]),
            mock.patch.object(vast_common, "destroy", _ORIG_VAST_COMMON["destroy"]),
            mock.patch.object(vast_common, "instance", _ORIG_VAST_COMMON["instance"]),
            mock.patch.object(vast_common, "call", side_effect=fake_call),
            mock.patch.object(vast_common, "POLL_SECONDS", 600),
            mock.patch.object(vast_common.time, "monotonic", side_effect=lambda: now[0]),
            mock.patch.object(vast_common.time, "sleep", side_effect=advance_sleep) as sleep_mock,
        ):
            result = self.run_branch()

        self.assertEqual(responses, [])
        sleep_mock.assert_not_called()
        self.assertTrue(result["destroyed"])
        self.assertIsNotNone(result["actual_cost_usd"])
        self.assertIn("起動を確認できないため削除します", result["held_reason"])
        self.assertNotIn("stop unconfirmed", result["held_reason"])
        self.assertEqual(self.notifications, [])
        self.worker.assert_not_called()

    def test_first_cycle_projection_at_reservation_allows_next_cycle(self):
        self.branch.rental["offer"].update(inet_down_cost=0, inet_up_cost=0)
        self.branch.rental["quote"]["total_usd"] = 2
        result = self.run_branch()
        self.assertEqual(self.cycles, [2, 3])
        self.assertEqual(result["completed_cycles"], 2)
        self.assertTrue(result["all_cycles_complete"])
        final = self.az / self.label / "cycle-0003/train/model.onnx"
        self.assertEqual(result["final_network_path"], str(final))
        self.assertEqual(final.read_bytes(), b"artifact")

    def test_first_cycle_projection_over_reservation_recovers_then_holds(self):
        self.branch.rental["offer"].update(inet_down_cost=0, inet_up_cost=0)
        self.branch.rental["quote"]["total_usd"] = 1.99
        result = self.run_branch()
        self.assertEqual(self.cycles, [2])
        self.assertEqual(result["completed_cycles"], 1)
        self.assertFalse(result["all_cycles_complete"])
        self.assertIn("project", result["held_reason"].lower())
        self.assertIn("reservation", result["held_reason"].lower())
        self.assertEqual(self.events, ["replay uploaded", "salvaged", ("stop", 555), ("destroy", 555)])
        self.assertEqual(self.recovered.read_bytes(), b"retained output")

    def _invalid_transfer_journal_payloads(self):
        cap = 125_000_000
        return (
            ("syntax", "{corrupt-json"),
            ("missing_field", json.dumps({"upload_bytes_cap": cap, "download_bytes_cap": cap})),
            (
                "negative_total",
                json.dumps(
                    {
                        "upload_bytes_cap": cap,
                        "download_bytes_cap": cap,
                        "uploaded": 0,
                        "downloaded": -1,
                    }
                ),
            ),
            (
                "exceeds_cap",
                json.dumps(
                    {
                        "upload_bytes_cap": cap,
                        "download_bytes_cap": cap,
                        "uploaded": 0,
                        "downloaded": cap + 1,
                    }
                ),
            ),
        )

    def test_corrupt_transfer_journal_stops_without_recovery_or_deletion_even_if_notification_fails(self):
        before_worker = []
        self.branch.rental["offer"]["storage_cost"] = 0.36

        def corrupt(command, **_kwargs):
            before_worker.extend(self.events)
            self.now += 3600
            (self.directory / "transfers.json").write_text("{corrupt-json", encoding="utf-8")
            return subprocess.CompletedProcess(command, 1)

        def failing_notify(message):
            self.notifications.append(message)
            raise RuntimeError("notify command failed")

        self.worker.side_effect = corrupt
        with redirect_stderr(io.StringIO()) as errors:
            result = self.run_branch(notify=failing_notify)
        self.assertIn("notify command failed", errors.getvalue())
        self.assertEqual(before_worker, ["replay uploaded"])
        self.assertEqual(self.salvage_calls, 0)
        self.assertFalse(self.recovered.exists())
        self.assertEqual(self.events, ["replay uploaded", ("stop", 555)])
        self.assertFalse(result["destroyed"])
        self.assertIsNone(result["actual_cost_usd"])
        self.assertGreaterEqual(len(self.notifications), 1)
        self.assertTrue(self.records)
        self.assertTrue(self.records[-1].get("journal_corrupt"))

    def test_unreadable_transfer_journal_after_jobs_start_skips_recovery_and_leaves_cost_unset(self):
        for case_name, payload in self._invalid_transfer_journal_payloads():
            with self.subTest(journal_case=case_name):
                self.directory = self.root / f"after-{case_name}"
                self.events.clear()
                self.records.clear()
                self.notifications.clear()
                self.salvage_calls = 0

                def corrupt_during_job(command, _payload=payload, **_kwargs):
                    self.now += 3600
                    (self.directory / "transfers.json").write_text(_payload, encoding="utf-8")
                    return subprocess.CompletedProcess(command, 1)

                self.worker.side_effect = corrupt_during_job
                result = self.run_branch()
                self.assertEqual(self.salvage_calls, 0)
                self.assertFalse((self.directory / "salvage").exists())
                self.assertEqual(self.events, ["replay uploaded", ("stop", 555)])
                self.assertFalse(result["destroyed"])
                self.assertIsNone(result["actual_cost_usd"])
                self.assertGreaterEqual(len(self.notifications), 1)
                self.assertTrue(self.records)
                self.assertTrue(self.records[-1].get("journal_corrupt"))
                self.assertTrue(result["held_reason"])

    def test_transient_transfer_journal_read_failure_after_cycle_is_retained_through_cleanup(self):
        original_load = rental.TransferJournal.load
        injected = False

        def fail_once_after_first_cycle(path):
            nonlocal injected
            if self.cycles == [2] and not injected:
                injected = True
                raise OSError("transient journal read error")
            return original_load(path)

        with mock.patch.object(rental.TransferJournal, "load", side_effect=fail_once_after_first_cycle):
            result = self.run_branch()
        self.assertEqual(self.cycles, [2])
        self.assertEqual(self.salvage_calls, 0)
        self.assertFalse(self.recovered.exists())
        self.assertEqual(self.events, ["replay uploaded", ("stop", 555)])
        self.assertFalse(result["destroyed"])
        self.assertIsNone(result["actual_cost_usd"])
        self.assertGreaterEqual(len(self.notifications), 1)
        self.assertIn("transient journal read error", result["held_reason"])
        self.assertTrue(self.records[-1].get("journal_corrupt"))

    def test_unreadable_transfer_journal_at_cleanup_after_clean_loop_exit_holds_branch(self):
        def stop_after_first_cycle_with_corrupt_journal():
            if len(self.cycles) == 1:
                (self.directory / "transfers.json").write_text("{corrupt-json", encoding="utf-8")
                return False
            return True

        result = self.run_branch(may_continue=stop_after_first_cycle_with_corrupt_journal)
        self.assertEqual(self.cycles, [2])
        self.assertEqual(self.salvage_calls, 0)
        self.assertFalse(self.recovered.exists())
        self.assertEqual(self.events, ["replay uploaded", ("stop", 555)])
        self.assertFalse(result["destroyed"])
        self.assertIsNone(result["actual_cost_usd"])
        self.assertGreaterEqual(len(self.notifications), 1)
        self.assertIn("training interrupted", result["held_reason"])
        self.assertIn("transfer journal unavailable", result["held_reason"])
        self.assertTrue(self.records[-1].get("journal_corrupt"))

    def test_unreadable_transfer_journal_before_jobs_start_skips_recovery_and_settles_at_transfer_cap(self):
        self.branch.rental["offer"]["storage_cost"] = 0.36
        destroy = vast_common.destroy

        def destroy_after_two_hours(instance):
            self.now += 7200
            destroy(instance)

        with mock.patch.object(vast_common, "destroy", side_effect=destroy_after_two_hours):
            for case_name, payload in self._invalid_transfer_journal_payloads():
                with self.subTest(journal_case=case_name):
                    self.directory = self.root / f"before-{case_name}"
                    self.events.clear()
                    self.records.clear()
                    self.notifications.clear()
                    self.salvage_calls = 0
                    self.worker.reset_mock()

                    def corrupt_before_job(_payload=payload):
                        self.now += 3600
                        (self.directory / "transfers.json").write_text(_payload, encoding="utf-8")
                        raise RuntimeError("replay upload interrupted before cycle start")

                    self.replay_hook = corrupt_before_job
                    result = self.run_branch()
                    self.worker.assert_not_called()
                    self.assertEqual(self.salvage_calls, 0)
                    self.assertFalse((self.directory / "salvage").exists())
                    self.assertEqual(self.events, ["replay uploaded", ("stop", 555), ("destroy", 555)])
                    self.assertTrue(result["destroyed"])
                    # $1.00 running, $0.10 stopped disk, and $0.25 reserved transfer cap.
                    self.assertAlmostEqual(result["actual_cost_usd"], 1.35, places=12)
                    self.assertIn("replay upload interrupted before cycle start", result["held_reason"])
                    self.assertIn("transfer journal unavailable", result["held_reason"])
                    self.assertTrue(self.records)
                    self.assertTrue(self.records[-1].get("journal_corrupt"))

    def test_recovery_failure_stops_without_deleting_the_instance(self):
        self.recovery_error = ValueError("salvage SHA-256 mismatch")
        self.worker.side_effect = lambda command, **_kwargs: subprocess.CompletedProcess(command, 1)
        result = self.run_branch()
        self.assertEqual(self.events, ["replay uploaded", ("stop", 555)])
        self.assertFalse(result["destroyed"])
        self.assertIsNone(result["actual_cost_usd"])
        self.assertEqual(len(self.notifications), 1, self.notifications)
        message = self.notifications[0]
        self.assertRegex(message, r"\b555\b")
        self.assertIn("salvage", message.lower())
        self.assertIn(str(self.recovery_error), message)

    def test_transfer_cap_stops_without_recovery_and_records_hold(self):
        self.worker.side_effect = lambda command, **_kwargs: subprocess.CompletedProcess(command, 75)
        result = self.run_branch()
        self.assertEqual(self.events, ["replay uploaded", ("stop", 555)])
        self.assertFalse(result["destroyed"])
        self.assertIsNone(result["actual_cost_usd"])
        self.assertEqual(len(self.notifications), 1, self.notifications)
        message = self.notifications[0].lower()
        self.assertIn("transfer", message)
        self.assertIn("cap", message)
        self.assertIn("exceed", message)
        self.assertTrue(self.records)
        self.assertTrue(self.records[-1].get("transfer_cap_exceeded"))

    def test_rental_run_branch_resumes_from_completed_cycles_on_nas(self):
        self.kind["cycles_per_branch"] = 3
        c2 = self.az / self.label / "cycle-0002"
        for sub in ("selfplay", "train", "check"):
            (c2 / sub).mkdir(parents=True, exist_ok=True)
        (c2 / "selfplay/chunk-00000.mnsd").write_bytes(b"c2-mnsd" * 20)
        (c2 / "selfplay/chunk-00000.json").write_text('{"chunk": 0}\n', encoding="utf-8")
        (c2 / "selfplay/config.json").write_text('{"games": 50}\n', encoding="utf-8")
        (c2 / "selfplay/summary.json").write_text(
            json.dumps({"games": 50, "chunks": 1, "training_positions": 2500,
                        "target_positions": 2500, "training_files": ["chunk-00000.mnsd"]}) + "\n",
            encoding="utf-8",
        )
        c2_bytes = b"c2-onnx" * 20
        c2_sha = hashlib.sha256(c2_bytes).hexdigest()
        base_sha = hashlib.sha256((self.az / "cycles-loop-rl3-base/cycle-0001/train/model.onnx").read_bytes()).hexdigest()
        (c2 / "train/model.onnx").write_bytes(c2_bytes)
        (c2 / "train/checkpoint.pt").write_bytes(b"c2-ckpt" * 30)
        (c2 / "train/summary.json").write_text(
            json.dumps({"cycle": 2, "network_sha256": c2_sha,
                        "config": {"seed": self.branch.train_seed_base + 2}}) + "\n",
            encoding="utf-8",
        )
        (c2 / "check/pytorch.json").write_text('{"positions": 16}\n', encoding="utf-8")
        pub2 = self.az / "nets" / self.label / "cycle-0002.onnx"
        pub2.parent.mkdir(parents=True, exist_ok=True)
        pub2.write_bytes(c2_bytes)
        (self.az / f"{self.label}.jsonl").write_text(
            json.dumps({
                **self.branch.settings, "cycle": 2, "cycles_dir": self.label,
                "base_cycles_dir": "cycles-loop-rl3-base", "branch_from": 1,
                "generation_commit": COMMIT, "trainer_commit": COMMIT,
                "generation_seed_offset": self.branch.generation_seed_offset,
                "generation": {"seed": 2 * 10**9 + self.branch.generation_seed_offset, "network_sha256": base_sha},
                "network_sha256": c2_sha, "machine": {"vast_instance": 111},
            }) + "\n",
            encoding="utf-8",
        )
        (self.az / f"{self.label}-sessions.jsonl").write_text(json.dumps({"cycle": 2}) + "\n", encoding="utf-8")

        uploaded_paths = []
        shell_commands = []
        orig_remote = rental.Remote

        class InspectingRemote(orig_remote):
            def shell(self, command, **kwargs):
                shell_commands.append(command)
                return super().shell(command, **kwargs)

            def upload(self, paths, destination, **kwargs):
                uploaded_paths.append((tuple(paths), destination))
                return super().upload(paths, destination, **kwargs)

            def upload_replay(self, root_dir, paths, **kwargs):
                uploaded_paths.append(("replay", tuple(paths)))
                return super().upload_replay(root_dir, paths, **kwargs)

        with mock.patch.object(rental, "Remote", InspectingRemote):
            result = self.run_branch()

        self.assertEqual(self.cycles, [3, 4])
        self.assertEqual(result["completed_cycles"], 3)
        self.assertTrue(result["all_cycles_complete"])
        self.assertEqual(result["final_network_path"], str(self.az / self.label / "cycle-0004/train/model.onnx"))
        self.assertTrue(any(f"/workspace/az/{self.label}/cycle-0002/train/model.onnx" in cmd for cmd in shell_commands))
        replay_entries = [entry[1] for entry in uploaded_paths if entry[0] == "replay"]
        self.assertEqual(len(replay_entries), 1)
        self.assertIn(c2 / "train/checkpoint.pt", replay_entries[0])
        self.assertIn(c2 / "selfplay/chunk-00000.mnsd", replay_entries[0])

class RentalRemoteRetryTests(unittest.TestCase):
    def test_rental_remote_retries_rsync_with_budget_accounting_on_upload_replay_and_salvage(self):
        with tempfile.TemporaryDirectory(prefix="minase-rental-retry-") as tmp:
            root = Path(tmp)
            f1 = root / "base/cycle-0001/selfplay/chunk-00000.mnsd"
            f1.parent.mkdir(parents=True)
            f1.write_bytes(b"r" * 200)

            j_ok = rental.TransferJournal(
                root / "j-ok.json", zero_vast.TransferTracker(upload_bytes_cap=500, download_bytes_cap=500)
            )
            j_ok.save()
            r_ok = rental.Remote("127.0.0.1", 2222, j_ok)
            seen_timeouts = []
            clock = [100.0]

            def rem_fn():
                val = clock[0]
                clock[0] -= 30.0
                return val

            def run_upload(argv, **kw):
                seen_timeouts.append(kw.get("timeout"))
                if len(seen_timeouts) == 1:
                    raise subprocess.TimeoutExpired(argv, kw.get("timeout"))
                return subprocess.CompletedProcess(argv, 0, "", "")

            with (
                mock.patch.object(rental.subprocess, "run", side_effect=run_upload),
                mock.patch.object(rental.time, "sleep") as sleep_up,
            ):
                r_ok.upload_replay(root, [f1], timeout=100.0, remaining_fn=rem_fn)
            self.assertEqual(len(seen_timeouts), 2)
            self.assertLess(seen_timeouts[1], seen_timeouts[0])
            self.assertEqual(sleep_up.call_count, 1)
            self.assertEqual(j_ok.tracker.uploaded, 400)

            # Unfunded retry on upload_replay raises TransferCapExceededError before 2nd rsync.
            j_cap = rental.TransferJournal(
                root / "j-cap.json", zero_vast.TransferTracker(upload_bytes_cap=300, download_bytes_cap=500)
            )
            j_cap.save()
            r_cap = rental.Remote("127.0.0.1", 2222, j_cap)
            with (
                mock.patch.object(rental.subprocess, "run", side_effect=subprocess.TimeoutExpired(["rsync"], 50)) as run_cap,
                mock.patch.object(rental.time, "sleep") as sleep_cap,
                self.assertRaises(zero_vast.TransferCapExceededError),
            ):
                r_cap.upload_replay(root, [f1], timeout=50.0)
            self.assertEqual(run_cap.call_count, 1)
            sleep_cap.assert_not_called()
            self.assertEqual(j_cap.tracker.uploaded, 200)

            # salvage retries exit code 12 once within download_bytes_cap, charging both attempts.
            payload = b"salvaged-bytes" * 10
            payload_sha = hashlib.sha256(payload).hexdigest()
            j_salv = rental.TransferJournal(
                root / "j-salv.json", zero_vast.TransferTracker(upload_bytes_cap=500, download_bytes_cap=500)
            )
            j_salv.save()
            r_salv = rental.Remote("127.0.0.1", 2222, j_salv)
            rsync_attempts = [0]

            def fake_salv_run(argv, **kw):
                if argv[0] == "rsync":
                    rsync_attempts[0] += 1
                    if rsync_attempts[0] == 1:
                        return subprocess.CompletedProcess(argv, 12, "", "code 12")
                    dest_dir = Path(argv[-1])
                    out_f = dest_dir / "lbl/out.txt"
                    out_f.parent.mkdir(parents=True, exist_ok=True)
                    out_f.write_bytes(payload)
                    return subprocess.CompletedProcess(argv, 0, "", "")
                return subprocess.CompletedProcess(argv, 0, f"{payload_sha}  /workspace/az/lbl/out.txt\n", "")

            with (
                mock.patch.object(rental.subprocess, "run", side_effect=fake_salv_run),
                mock.patch.object(rental.time, "sleep") as sleep_salv,
            ):
                r_salv.salvage(root / "nas", root / "salv", "lbl", files={"lbl/out.txt": len(payload)})
            self.assertEqual(rsync_attempts[0], 2)
            self.assertEqual(sleep_salv.call_count, 1)
            self.assertEqual(j_salv.tracker.downloaded, 2 * len(payload))
            self.assertEqual((root / "salv/lbl/out.txt").read_bytes(), payload)


if __name__ == "__main__":
    unittest.main()
