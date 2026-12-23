#!/usr/bin/env python3
"""Spec-first unit tests for scripts/vast/zero parent setup, offer selection, reservation, and lifecycle."""

import hashlib
import json
import os
from pathlib import Path
import shutil
import stat
import subprocess
import sys
import tempfile
import unittest
from unittest import mock

REPO_ROOT = Path(__file__).resolve().parents[3]
if str(REPO_ROOT) not in sys.path:
    sys.path.insert(0, str(REPO_ROOT))

from scripts.vast.common import common as vast_common
from scripts.vast.zero import rental, zero_vast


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


class TransferAndReservationTests(unittest.TestCase):
    def setUp(self):
        self._tmp = tempfile.TemporaryDirectory(prefix="minase-vast-zero-quote-")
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

    def test_transfer_estimate_applies_replay_cap_and_one_retry_multiplier(self):
        # Each cycle has 100 games; replay_buffer_games=200 selects cycles 2 and 3 only.
        est_200 = zero_vast.estimate_transfer_bytes(
            alphazero_root=self.az,
            base_cycles_dir="cycles-loop-rl3-base",
            branch_from=3,
            num_cycles=10,
            replay_buffer_games=200,
            commit=COMMIT,
        )
        est_300 = zero_vast.estimate_transfer_bytes(
            alphazero_root=self.az,
            base_cycles_dir="cycles-loop-rl3-base",
            branch_from=3,
            num_cycles=10,
            replay_buffer_games=300,
            commit=COMMIT,
        )
        c1_mnsd = sum(
            (self.az / f"cycles-loop-rl3-base/cycle-0001/selfplay/chunk-0000{i}.mnsd").stat().st_size
            for i in (0, 1)
        )
        # Upload cap includes 1 retry (2x), so adding cycle 1 increases upload_bytes_cap by exactly 2 * c1_mnsd.
        self.assertEqual(est_300.upload_bytes_cap - est_200.upload_bytes_cap, 2 * c1_mnsd)
        self.assertGreater(est_200.download_bytes_cap, 0)

        # Missing ORT archive or missing teacher file must fail fast so we refuse to rent.
        (self.az / "src" / zero_vast.ORT_ARCHIVE).unlink()
        with self.assertRaises(ValueError):
            zero_vast.estimate_transfer_bytes(
                alphazero_root=self.az,
                base_cycles_dir="cycles-loop-rl3-base",
                branch_from=3,
                num_cycles=10,
                replay_buffer_games=200,
                commit=COMMIT,
            )

    def test_reservation_formula_and_exact_budget_boundary(self):
        offer = make_offer(
            dph_total=2.0,
            storage_cost=0.36,
            inet_down_cost=0.01,
            inet_up_cost=0.02,
        )
        quote = zero_vast.compute_reservation(
            offer,
            estimated_branch_hours=3.0,
            disk_gb=100,
            upload_bytes_cap=10_000_000_000,    # 10 GB uploaded -> billed at inet_down_cost = $0.10
            download_bytes_cap=5_000_000_000,   # 5 GB downloaded -> billed at inet_up_cost = $0.10
        )
        self.assertEqual(quote.max_runtime_hours, 6.0)
        self.assertEqual(quote.self_stop_hours, 5.5)
        self.assertAlmostEqual(quote.compute_usd, 12.0, places=12)
        self.assertAlmostEqual(quote.transfer_cap_usd, 0.20, places=12)
        # 100 GB * $0.36 / 720 h * 168 h = $8.40
        self.assertAlmostEqual(quote.stopped_disk_7d_usd, 8.40, places=12)
        self.assertAlmostEqual(quote.total_usd, 20.60, places=12)

        # Exact boundary: available_budget_usd == quote.total_usd is accepted; slightly below is rejected.
        accepted = zero_vast.select_offers(
            [offer],
            available_budget_usd=quote.total_usd,
            estimated_branch_hours=3.0,
            disk_gb=100,
            upload_bytes_cap=10_000_000_000,
            download_bytes_cap=5_000_000_000,
        )
        self.assertEqual(len(accepted), 1)
        rejected = zero_vast.select_offers(
            [offer],
            available_budget_usd=quote.total_usd - 1e-9,
            estimated_branch_hours=3.0,
            disk_gb=100,
            upload_bytes_cap=10_000_000_000,
            download_bytes_cap=5_000_000_000,
        )
        self.assertEqual(rejected, [])


class OfferSelectionTests(unittest.TestCase):
    def test_filters_technical_specs_without_gpu_name_and_sorts_by_hourly_price(self):
        good_1gpu_l40s = make_offer(
            id=1, gpu_name="L40S", num_gpus=1, cpu_cores_effective=8.0, cpu_ram=32768, dph_total=0.95,
        )
        good_2gpu_5090 = make_offer(
            id=2, gpu_name="RTX_5090", num_gpus=2, cpu_cores_effective=16.0, cpu_ram=65536, dph_total=1.40,
        )
        good_4gpu_4090 = make_offer(
            id=3, gpu_name="RTX_4090", num_gpus=4, cpu_cores_effective=32.0, cpu_ram=131072, dph_total=1.20,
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
        ]
        selected = zero_vast.select_offers(
            [good_2gpu_5090, *bad_offers, good_4gpu_4090, good_1gpu_l40s],
            available_budget_usd=50.0,
            estimated_branch_hours=3.0,
            disk_gb=100,
            upload_bytes_cap=1_000_000_000,
            download_bytes_cap=1_000_000_000,
        )
        self.assertEqual([offer["id"] for offer, _ in selected], [1, 3, 2])


class LifecycleAndSafetyTests(unittest.TestCase):
    def test_auth_failure_returns_false_and_prevents_rental(self):
        def expired_call(_seconds, *_args, **_kwargs):
            raise vast_common.AuthenticationExpired("401 expired")

        ok, instances = zero_vast.check_auth_and_list_instances(call_fn=expired_call)
        self.assertFalse(ok)
        self.assertEqual(instances, [])

    def test_first_cycle_cost_projection_and_transfer_cap_guard(self):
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

        tracker = zero_vast.TransferTracker(upload_bytes_cap=1000, download_bytes_cap=2000)
        tracker.record_upload(600)
        tracker.record_upload(400)
        with self.assertRaises(zero_vast.TransferCapExceededError):
            tracker.record_upload(1)
        tracker.record_download(2000)
        with self.assertRaises(zero_vast.TransferCapExceededError):
            tracker.record_download(1)

    def test_reconcile_labeled_instances_salvages_destroys_and_notifies_on_destroy_failure(self):
        destroyed = []
        salvaged = []
        notifications = []

        instances = [
            {"id": 77, "label": "minase-loop-runA-b0001", "actual_status": "running", "dph_total": 1.5},
            {"id": 88, "label": "unrelated-instance", "actual_status": "running", "dph_total": 1.5},
        ]
        outcomes = zero_vast.reconcile_run_instances(
            run_name="runA",
            instances=instances,
            salvage_fn=lambda inst: salvaged.append(inst["id"]),
            destroy_fn=lambda inst_id: destroyed.append(inst_id),
            notify_fn=lambda msg: notifications.append(msg),
        )
        self.assertEqual(salvaged, [77])
        self.assertEqual(destroyed, [77])
        self.assertEqual(notifications, [])
        self.assertTrue(outcomes.all_destroyed)

        # If destroy fails (e.g. 2FA expired), notify immediately and report unconfirmed deletion!
        def failing_destroy(_inst_id):
            raise vast_common.AuthenticationExpired("2FA required")

        outcomes_fail = zero_vast.reconcile_run_instances(
            run_name="runA",
            instances=instances,
            salvage_fn=lambda inst: None,
            destroy_fn=failing_destroy,
            notify_fn=lambda msg: notifications.append(msg),
        )
        self.assertFalse(outcomes_fail.all_destroyed)
        self.assertEqual(outcomes_fail.remaining_ids, (77,))
        self.assertEqual(len(notifications), 1)

    def test_check_outputs_runs_when_deployed_to_shallow_directory(self):
        # On Vast, check_outputs.py runs at /workspace/check_outputs.py (only 2 parent levels).
        shallow_dir = Path("/tmp") / f"minase-check-{os.getpid()}"
        if shallow_dir.exists():
            shutil.rmtree(shallow_dir)
        shallow_dir.mkdir()
        self.addCleanup(lambda: shutil.rmtree(shallow_dir, ignore_errors=True))

        deployed = shallow_dir / "check_outputs.py"
        shutil.copyfile(REPO_ROOT / "scripts/vast/zero/check_outputs.py", deployed)
        self.assertEqual(len(deployed.resolve().parents), 3)

        # Verify importing/running at depth 2 (/tmp/check_outputs_<pid>.py) also works!
        top_deployed = Path("/tmp") / f"check_outputs_{os.getpid()}.py"
        shutil.copyfile(REPO_ROOT / "scripts/vast/zero/check_outputs.py", top_deployed)
        self.addCleanup(lambda: top_deployed.unlink(missing_ok=True))
        self.assertEqual(len(top_deployed.resolve().parents), 2)

        src = shallow_dir / "src"
        (src / "target/release").mkdir(parents=True)
        (src / "tools/train/zero").mkdir(parents=True)
        fake_minase = src / "target/release/minase"
        fake_minase.write_text(
            "#!/usr/bin/env python3\n"
            "import pathlib, sys\n"
            "for line in sys.stdin.read().splitlines():\n"
            "    if line.startswith('nn-eval out '):\n"
            "        out = pathlib.Path(line.split(' ', 2)[2])\n"
            "        out.parent.mkdir(parents=True, exist_ok=True)\n"
            "        out.write_text('{\"ok\": true}\\n')\n"
            "print('info string end')\n",
            encoding="utf-8",
        )
        fake_minase.chmod(fake_minase.stat().st_mode | stat.S_IXUSR)
        (src / "tools/train/zero/nn_compare.py").write_text(
            "import sys\nprint('{\"max_diff\": 0.0}')\nsys.exit(0)\n",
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
                str(top_deployed),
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
        summary = json.loads((out_dir / "summary.json").read_text(encoding="utf-8"))
        self.assertEqual(len(summary["results"]), 6)
        self.assertTrue(all(r["exit_code"] == 0 for r in summary["results"]))

    def test_offer_query_malformed_offer_handling_label_isolation_and_stopped_billing(self):
        # 1. list_offers must specify --storage, -o dph, and num_gpus<=4 (not 'in [1,2,4]' which Vast rejects).
        captured_args = []

        def fake_call(_timeout, *args):
            captured_args.extend(args)
            return "[]"

        with mock.patch.object(vast_common, "call", side_effect=fake_call):
            self.assertEqual(rental.list_offers(disk_gb=100), [])
        self.assertIn("--storage", captured_args)
        self.assertIn("100", captured_args)
        self.assertIn("-o", captured_args)
        self.assertIn("dph", captured_args)
        query_str = captured_args[2]
        self.assertIn("num_gpus<=4", query_str)
        self.assertNotIn("in [1,2,4]", query_str)

        # 2. Malformed offer missing inet_down_cost must be skipped without crashing select_offers.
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

        # 3. Run "a" must not match instances belonging to run "a-b".
        self.assertTrue(zero_vast.is_run_instance_label("minase-loop-a-control-1", "a"))
        self.assertTrue(zero_vast.is_run_instance_label("minase-loop-a-b0001", "a"))
        self.assertFalse(zero_vast.is_run_instance_label("minase-loop-a-b-control-1", "a"))
        self.assertFalse(zero_vast.is_run_instance_label("minase-loop-a-b-b0001", "a"))

        # 4. Billing charges dph_total only during running interval and storage rate while stopped.
        offer = make_offer(dph_total=2.0, storage_cost=0.36)  # 100 GB * 0.36 / 720 = $0.05/h stopped disk
        cost = zero_vast.compute_actual_vast_cost(
            offer,
            started=1000.0,
            stopped_at=4600.0,      # 1.0 hour running -> $2.00
            destroyed_at=40600.0,   # 10.0 hours stopped -> $0.50
            disk_gb=100,
            transfer_cost_usd=0.25,
        )
        self.assertAlmostEqual(cost, 2.75, places=12)

    def test_run_branch_create_failure_preupload_projection_and_fault_tolerant_cleanup(self):
        with tempfile.TemporaryDirectory(prefix="minase-rental-run-") as tmp:
            root = Path(tmp)
            az, parent = build_mini_alphazero_root(root, cycles=3)
            zero_vast.prepare_parent_reference(
                alphazero_root=az,
                source_series="cycles-rl2-az",
                parent_run_dir=parent,
                target_base_dir="cycles-loop-rl3-base",
                last_cycle=3,
            )
            offer = make_offer(dph_total=1.0, storage_cost=0.36, inet_down_cost=1.0, inet_up_cost=0.01)
            est = zero_vast.estimate_transfer_bytes(
                alphazero_root=az,
                base_cycles_dir="cycles-loop-rl3-base",
                branch_from=3,
                num_cycles=2,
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
            kind = {
                "base_cycles_dir": "cycles-loop-rl3-base",
                "branch_from": 3,
                "cycles_per_branch": 2,
                "estimated_branch_hours": 3.0,
                "disk_gb": 100,
            }
            settings = {
                "replay_buffer_games": 300,
                "nn_cp_per_logit": 1072.65,
                "batch_size": 1024,
                "micro_batch_size": 256,
            }

            class BranchStub:
                branch_id = "b0001"
                generation_seed_offset = 20_000_000
                train_seed_base = 1_000_000
                rental = {
                    "label": "minase-loop-r1-b0001",
                    "offer": offer,
                    "quote": {
                        "max_runtime_hours": quote.max_runtime_hours,
                        "self_stop_hours": quote.self_stop_hours,
                        "compute_usd": quote.compute_usd,
                        "transfer_cap_usd": quote.transfer_cap_usd,
                        "stopped_disk_7d_usd": quote.stopped_disk_7d_usd,
                        "total_usd": quote.total_usd,
                    },
                    "transfer": {
                        "upload_bytes_cap": est.upload_bytes_cap,
                        "download_bytes_cap": est.download_bytes_cap,
                    },
                }

            BranchStub.settings = settings

            # Case A: common.create fails (e.g. no_such_ask) and 0 instances exist -> transient_create_failure=True, destroyed=True, actual_cost_usd=0.0.
            with (
                mock.patch.object(zero_vast, "check_auth_and_list_instances", return_value=(True, [])),
                mock.patch.object(vast_common, "create", side_effect=vast_common.VastError("no_such_ask")),
            ):
                res_fail = rental.run_branch(
                    repo=REPO_ROOT,
                    root=az,
                    directory=root / "branch-create-fail",
                    commit=COMMIT,
                    kind=kind,
                    branch=BranchStub(),
                    harness=Path("/bin/true"),
                    record=lambda _info: None,
                    notify=lambda _msg: None,
                    run_deadline=9_999_999_999.0,
                    may_continue=lambda: True,
                )
            self.assertTrue(res_fail["destroyed"])
            self.assertEqual(res_fail["actual_cost_usd"], 0.0)
            self.assertTrue(res_fail.get("transient_create_failure"))

            # Case B1: Replay pre-upload precedes worker; worker runs & corrupts transfers.json; salvage succeeds;
            # notify fails -> MUST stop & destroy, and settle using reserved transfer_cap_usd (not stale pre-worker journal!).
            events_order = []
            stopped_ids = []
            destroyed_ids = []
            branch_dir = root / "branch-corrupt"

            class CompleteFakeRemote:
                salvage_error = None

                def __init__(self, _host, _port, journal):
                    self.journal = journal

                def shell(self, *_args, **_kwargs):
                    return ""

                def upload(self, paths, *_args, **_kwargs):
                    self.journal.record("upload", sum(p.stat().st_size for p in paths))

                def upload_replay(self, _root_dir, paths, **_kwargs):
                    events_order.append("upload_replay")
                    self.journal.record("upload", sum(p.stat().st_size for p in paths))

                def salvage_inventory(self, _label):
                    events_order.append("salvage_inventory")
                    if self.salvage_error is not None:
                        raise self.salvage_error
                    return {}

                def salvage(self, *_args, **_kwargs):
                    events_order.append("salvage")
                    if self.salvage_error is not None:
                        raise self.salvage_error

            def corrupt_cycle_run(*_args, **_kwargs):
                events_order.append("worker_ran")
                (branch_dir / "transfers.json").write_text("{corrupt-json", encoding="utf-8")
                return subprocess.CompletedProcess(["worker"], 1)

            def failing_notify(_msg):
                raise RuntimeError("notify command failed")

            with (
                mock.patch.object(zero_vast, "check_auth_and_list_instances", return_value=(True, [])),
                mock.patch.object(vast_common, "create", return_value=555),
                mock.patch.object(vast_common, "wait_running"),
                mock.patch.object(vast_common, "ssh_address", return_value=("127.0.0.1", 2222)),
                mock.patch.object(vast_common, "wait_ssh"),
                mock.patch.object(vast_common, "instance", return_value={"end_date": 9_999_999_999.0, "actual_status": "running"}),
                mock.patch.object(vast_common, "stop", side_effect=lambda i: stopped_ids.append(i)),
                mock.patch.object(vast_common, "destroy", side_effect=lambda i: destroyed_ids.append(i)),
                mock.patch.object(rental, "Remote", CompleteFakeRemote),
                mock.patch.object(rental.subprocess, "run", side_effect=corrupt_cycle_run),
            ):
                res_corrupt = rental.run_branch(
                    repo=REPO_ROOT,
                    root=az,
                    directory=branch_dir,
                    commit=COMMIT,
                    kind=kind,
                    branch=BranchStub(),
                    harness=Path("/bin/true"),
                    record=lambda _info: None,
                    notify=failing_notify,
                    run_deadline=9_999_999_999.0,
                    may_continue=lambda: True,
                )
            self.assertIn("upload_replay", events_order)
            self.assertIn("worker_ran", events_order)
            self.assertLess(events_order.index("upload_replay"), events_order.index("worker_ran"))
            self.assertEqual(stopped_ids, [555])
            self.assertEqual(destroyed_ids, [555])
            self.assertTrue(res_corrupt["destroyed"])
            self.assertGreaterEqual(res_corrupt["actual_cost_usd"], quote.transfer_cap_usd)

            # Case B2: Salvage FAILS after worker started -> MUST stop instance, MUST NOT destroy unrecovered artifacts!
            stopped_unsalvaged = []
            destroyed_unsalvaged = []

            class FailingSalvageRemote(CompleteFakeRemote):
                def salvage(self, *_args, **_kwargs):
                    raise ValueError("salvage SHA-256 mismatch")

            with (
                mock.patch.object(zero_vast, "check_auth_and_list_instances", return_value=(True, [])),
                mock.patch.object(vast_common, "create", return_value=556),
                mock.patch.object(vast_common, "wait_running"),
                mock.patch.object(vast_common, "ssh_address", return_value=("127.0.0.1", 2222)),
                mock.patch.object(vast_common, "wait_ssh"),
                mock.patch.object(vast_common, "instance", return_value={"end_date": 9_999_999_999.0, "actual_status": "running"}),
                mock.patch.object(vast_common, "stop", side_effect=lambda i: stopped_unsalvaged.append(i)),
                mock.patch.object(vast_common, "destroy", side_effect=lambda i: destroyed_unsalvaged.append(i)),
                mock.patch.object(rental, "Remote", FailingSalvageRemote),
                mock.patch.object(
                    rental.subprocess,
                    "run",
                    return_value=subprocess.CompletedProcess(["worker"], 1),
                ),
            ):
                res_unsalvaged = rental.run_branch(
                    repo=REPO_ROOT,
                    root=az,
                    directory=root / "branch-unsalvaged",
                    commit=COMMIT,
                    kind=kind,
                    branch=BranchStub(),
                    harness=Path("/bin/true"),
                    record=lambda _info: None,
                    notify=lambda _msg: None,
                    run_deadline=9_999_999_999.0,
                    may_continue=lambda: True,
                )
            self.assertEqual(stopped_unsalvaged, [556])
            self.assertEqual(destroyed_unsalvaged, [])
            self.assertFalse(res_unsalvaged["destroyed"])

            # Case B3: Worker exits 75 (TransferCapExceededError) -> MUST stop & notify, MUST NOT salvage or destroy!
            stopped_cap = []
            destroyed_cap = []
            salvage_called = []

            class SpySalvageRemote(CompleteFakeRemote):
                def salvage(self, *_args, **_kwargs):
                    salvage_called.append(True)

            with (
                mock.patch.object(zero_vast, "check_auth_and_list_instances", return_value=(True, [])),
                mock.patch.object(vast_common, "create", return_value=557),
                mock.patch.object(vast_common, "wait_running"),
                mock.patch.object(vast_common, "ssh_address", return_value=("127.0.0.1", 2222)),
                mock.patch.object(vast_common, "wait_ssh"),
                mock.patch.object(vast_common, "instance", return_value={"end_date": 9_999_999_999.0, "actual_status": "running"}),
                mock.patch.object(vast_common, "stop", side_effect=lambda i: stopped_cap.append(i)),
                mock.patch.object(vast_common, "destroy", side_effect=lambda i: destroyed_cap.append(i)),
                mock.patch.object(rental, "Remote", SpySalvageRemote),
                mock.patch.object(
                    rental.subprocess,
                    "run",
                    return_value=subprocess.CompletedProcess(["worker"], 75),
                ),
            ):
                res_cap = rental.run_branch(
                    repo=REPO_ROOT,
                    root=az,
                    directory=root / "branch-cap",
                    commit=COMMIT,
                    kind=kind,
                    branch=BranchStub(),
                    harness=Path("/bin/true"),
                    record=lambda _info: None,
                    notify=lambda _msg: None,
                    run_deadline=9_999_999_999.0,
                    may_continue=lambda: True,
                )
            self.assertEqual(stopped_cap, [557])
            self.assertEqual(salvage_called, [])
            self.assertEqual(destroyed_cap, [])
            self.assertFalse(res_cap["destroyed"])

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

            exists_queries = []

            class FakeBaseRemote:
                def __init__(self, _trace):
                    self.wait_states = ["running", 0]

                def wait(self, _stem, _watch, _known, _seconds):
                    return self.wait_states.pop(0), []

                def exists(self, relative):
                    exists_queries.append(relative)
                    return True

                def size(self, _relative):
                    return 600  # exceeds download_bytes_cap=500!

                def download(self, _relative, _target, _timeout):
                    pass

            class FakeRunner:
                def __init__(self, _opts, remote):
                    self.remote = remote

                def run(self):
                    # Before wait(), exists() delegates to base remote (resume check).
                    assert self.remote.exists("b/cycle-0101/train/checkpoint.pt") is True
                    # While wait() reports "running" on train stem, intermediate checkpoint download is suppressed.
                    st, _ = self.remote.wait("b/cycle-0101/train", None, frozenset(), 60)
                    assert st == "running"
                    assert self.remote.exists("b/cycle-0101/train/checkpoint.pt") is False
                    # Once wait() reports exit code 0, exists() returns True again and download enforces cap!
                    st, _ = self.remote.wait("b/cycle-0101/train", None, frozenset(), 60)
                    assert st == 0
                    assert self.remote.exists("b/cycle-0101/train/checkpoint.pt") is True
                    self.remote.download("b/cycle-0101/train/checkpoint.pt", root / "ckpt.pt", 60)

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
            # Base exists() was called twice (before wait and after exit 0), NOT during "running"!
            self.assertEqual(len(exists_queries), 2)

    def test_ensure_source_archive_materializes_tar_from_git_and_rejects_bad_inputs(self):
        import subprocess
        import tarfile

        with tempfile.TemporaryDirectory(prefix="minase-src-archive-") as tmp:
            root = Path(tmp)
            repo = root / "repo"
            repo.mkdir()
            git_env = {
                **os.environ,
                "GIT_CONFIG_GLOBAL": "/dev/null",
                "GIT_CONFIG_NOSYSTEM": "1",
                "GIT_AUTHOR_NAME": "Test",
                "GIT_AUTHOR_EMAIL": "test@example.com",
                "GIT_COMMITTER_NAME": "Test",
                "GIT_COMMITTER_EMAIL": "test@example.com",
            }
            subprocess.run(
                ["git", "-C", str(repo), "init", "-b", "master"],
                check=True,
                capture_output=True,
                env=git_env,
            )
            (repo / "README.txt").write_text("hello source archive\n", encoding="utf-8")
            subprocess.run(
                ["git", "-C", str(repo), "add", "README.txt"],
                check=True,
                capture_output=True,
                env=git_env,
            )
            subprocess.run(
                ["git", "-C", str(repo), "commit", "-m", "chore: init"],
                check=True,
                capture_output=True,
                env=git_env,
            )
            head = subprocess.run(
                ["git", "-C", str(repo), "rev-parse", "HEAD"],
                check=True,
                capture_output=True,
                text=True,
                env=git_env,
            ).stdout.strip()

            az = root / "az"
            az.mkdir()
            expected_path = az / "src" / f"minase-{head}.tar"
            self.assertFalse(expected_path.exists())

            created = zero_vast.ensure_source_archive(repo_root=repo, alphazero_root=az, commit=head)
            self.assertEqual(created, expected_path)
            self.assertTrue(expected_path.is_file())
            with tarfile.open(expected_path, "r") as tf:
                self.assertIn("README.txt", tf.getnames())
                self.assertEqual(tf.extractfile("README.txt").read(), b"hello source archive\n")

            # Idempotent second call reuses existing archive without rewriting its bytes
            expected_path.write_bytes(b"sentinel-existing-archive")
            again = zero_vast.ensure_source_archive(repo_root=repo, alphazero_root=az, commit=head)
            self.assertEqual(again, expected_path)
            self.assertEqual(expected_path.read_bytes(), b"sentinel-existing-archive")

            # Invalid commit strings, missing commits, empty archives, and symlinks fail fast with ValueError
            uppercase_head = head.upper() if any(ch in head for ch in "abcdef") else "A" * 40
            for bad_commit in ("HEAD", "../etc/passwd", head[:39], uppercase_head):
                with self.subTest(bad_commit=bad_commit):
                    with self.assertRaises(ValueError):
                        zero_vast.ensure_source_archive(repo_root=repo, alphazero_root=az, commit=bad_commit)
            missing_commit = "f" * 40
            with self.assertRaises(ValueError):
                zero_vast.ensure_source_archive(repo_root=repo, alphazero_root=az, commit=missing_commit)
            self.assertFalse((az / "src" / f"minase-{missing_commit}.tar").exists())
            self.assertEqual(list((az / "src").glob(".minase-*")), [])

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
                zero_vast.ensure_source_archive(repo_root=repo, alphazero_root=az_symlink, commit=head)

            az_bad_src = root / "az-bad-src"
            az_bad_src.mkdir()
            (az_bad_src / "src").symlink_to(az / "src")
            with self.assertRaises(ValueError):
                zero_vast.ensure_source_archive(repo_root=repo, alphazero_root=az_bad_src, commit=head)


if __name__ == "__main__":
    unittest.main()
