"""Provision, check, run, and recover a single rented training machine."""
from dataclasses import asdict
from datetime import datetime, timezone
import json
import os
from pathlib import Path
import re
import shlex
import shutil
import subprocess
import sys
import tempfile
import time

from . import zero_vast
from ..common import common

SCRIPT_DIR = Path(__file__).resolve().parent
IMAGE = "nvidia/cuda:13.0.3-base-ubuntu24.04"


def list_offers(*, disk_gb: int = 100):
    rows = json.loads(common.call(
        60, "search", "offers",
        "reliability>0.98 verified=true rentable=true direct_port_count>=1 cuda_vers>=13.0 pcie_bw>=20 "
        "gpu_ram>=16 compute_cap>=800 dlperf>=64 "
        "inet_down>=500 inet_up>=200 "
        f"num_gpus<=4 cpu_cores_effective>=8 cpu_ram>=32 disk_space>={disk_gb}",
        "--storage", str(disk_gb), "-o", "dph", "--type", "on-demand", "--raw", "--limit", "200",
    ))
    if not isinstance(rows, list):
        raise ValueError("expected Vast offer list")
    return rows


def _safe_notify(notify, message):
    try:
        notify(message)
    except Exception as error:
        print(f"Vast notification failed: {error}", file=sys.stderr)


class TransferJournal:
    def __init__(self, path, tracker):
        self.path = path
        self.tracker = tracker

    @classmethod
    def load(cls, path):
        data = json.loads(path.read_text(encoding="utf-8"))
        if not isinstance(data, dict) or data.keys() != {
            "upload_bytes_cap", "download_bytes_cap", "uploaded", "downloaded",
        }:
            raise ValueError("transfer journal must contain exactly the four transfer fields")
        return cls(path, zero_vast.TransferTracker(**data))

    def save(self):
        with tempfile.NamedTemporaryFile(mode="w", dir=self.path.parent, delete=False) as output:
            json.dump(asdict(self.tracker), output)
            output.flush()
            os.fsync(output.fileno())
        Path(output.name).replace(self.path)

    def record(self, direction, count):
        record = {"upload": self.tracker.record_upload, "download": self.tracker.record_download}[direction]
        record(count)
        self.save()

    def cost(self, offer):
        return (self.tracker.uploaded / 1e9 * offer["inet_down_cost"]
                + self.tracker.downloaded / 1e9 * offer["inet_up_cost"])


class Remote:
    def __init__(self, host, port, journal):
        address = f"[{host}]" if ":" in host else host
        self.address = f"root@{address}"
        self.scp_address = f"root@[{host}]" if ":" in host else self.address
        self.ssh = ["ssh", *common.ssh_options(port, "-p")]
        self.scp = ["scp", *common.ssh_options(port, "-P")]
        self.journal = journal

    def shell(self, command, *, timeout=60):
        return subprocess.run([*self.ssh, self.address, command], check=True,
                              capture_output=True, text=True, timeout=timeout).stdout

    def upload(self, paths, destination, timeout=600):
        self.journal.record("upload", sum(map(zero_vast._size, paths)))
        subprocess.run([*self.scp, "--", *map(str, paths), f"{self.scp_address}:{destination}"],
                       check=True, timeout=timeout)
        for path in paths:
            remote_path = f"{destination.rstrip('/')}/{path.name}"
            digest = self.shell(shlex.join(["sha256sum", "--", remote_path]), timeout=timeout).split()[0]
            if digest != zero_vast._digest(path):
                raise ValueError(f"upload SHA-256 mismatch: {path}")

    def _rsync(self, argv, *, direction, byte_count, timeout, remaining_fn=None, staging=None):
        size_timeout = 120 + byte_count / 250_000
        for attempt in range(6):
            self.journal.record(direction, byte_count)
            if attempt:
                time.sleep(30)
                if staging is not None:
                    shutil.rmtree(staging)
                    staging.mkdir()
            attempt_timeout = min(remaining_fn(), size_timeout) if remaining_fn is not None else timeout
            try:
                result = subprocess.run(argv, check=False, capture_output=True, text=True,
                                        stdin=subprocess.DEVNULL, timeout=attempt_timeout)
            except subprocess.TimeoutExpired as error:
                if attempt == 5:
                    raise RuntimeError(f"rsync timed out after {attempt_timeout} seconds") from error
            else:
                if result.returncode == 0:
                    return
                detail = result.stderr + result.stdout
                transient = (result.returncode in (12, 30, 35, 255)
                             or re.search(r"\bHTTP(?:\s+Error|/[0-9.]+)?\s*:?\s*429\b", detail) is not None
                             or re.search(r"\b(?:code|status) 255\b", detail) is not None)
                if not transient or attempt == 5:
                    raise RuntimeError(f"rsync exited {result.returncode}: {detail.strip()}")

    def upload_replay(self, root, paths, *, timeout, remaining_fn=None):
        names = [path.relative_to(root).as_posix() for path in paths]
        byte_count = sum(map(zero_vast._size, paths))
        with tempfile.NamedTemporaryFile() as manifest:
            manifest.write(b"".join(os.fsencode(name) + b"\0" for name in names))
            manifest.flush()
            self._rsync(["rsync", "-a", "-s", "--from0", "--files-from", manifest.name,
                         "-e", shlex.join(self.ssh), "--", f"{root}/", f"{self.address}:/workspace/az/"],
                        direction="upload", byte_count=byte_count, timeout=timeout, remaining_fn=remaining_fn)
        # The cycle runner compares all replay input digests before training.

    def salvage_inventory(self, label):
        script = """
import json, os, pathlib, re, sys
root = pathlib.Path('/workspace/az')
label = sys.argv[1]
files = {}
for path in root.rglob('*'):
    relative = path.relative_to(root)
    if path.is_symlink():
        raise ValueError('symlink in remote artifacts')
    if not path.is_file():
        continue
    if path.suffix == '.pid' and not path.with_suffix('.exit').exists():
        pid = path.read_text().strip()
        if not re.fullmatch('[1-9][0-9]*', pid):
            raise ValueError('invalid PID in ' + str(path))
        try:
            state = pathlib.Path('/proc/' + pid + '/stat').read_text().rsplit(')', 1)[1].split()[0]
        except FileNotFoundError:
            pass
        else:
            if state not in ('Z', 'X'):
                raise RuntimeError('remote job still active: ' + str(path))
    if 'trt-cache' not in relative.parts and relative.parts[0] in (label, label + '-precheck'):
        files[str(relative)] = path.stat().st_size
print(json.dumps(files))
"""
        return json.loads(self.shell(shlex.join(["python3", "-c", script, label]), timeout=120))

    def salvage(self, root, output, label, *, files=None):
        if files is None:
            files = self.salvage_inventory(label)
        pending = []
        hashes = {}
        for name in sorted(files):
            relative = zero_vast._relative(name)
            command = shlex.join(["sha256sum", "--", str(Path("/workspace/az") / relative)])
            hashes[name] = self.shell(command, timeout=600).split()[0]
            local = root / relative
            saved = output / relative
            if not any(path.is_file() and zero_vast._digest(path) == hashes[name] for path in (local, saved)):
                pending.append(name)
        if not pending:
            return
        byte_count = sum(files[name] for name in pending)
        output.mkdir(parents=True, exist_ok=True)
        with tempfile.NamedTemporaryFile() as manifest, tempfile.TemporaryDirectory(dir=output) as temporary:
            manifest.write(b"".join(os.fsencode(name) + b"\0" for name in pending))
            manifest.flush()
            self._rsync(["rsync", "-a", "-s", "--from0", "--files-from", manifest.name,
                         "-e", shlex.join(self.ssh), "--", f"{self.address}:/workspace/az/", temporary],
                        direction="download", byte_count=byte_count, timeout=120 + byte_count / 250_000,
                        staging=Path(temporary))
            for name in pending:
                if zero_vast._digest(Path(temporary) / name) != hashes[name]:
                    raise ValueError(f"salvage SHA-256 mismatch: {name}")
            for name in pending:
                target = output / name
                target.parent.mkdir(parents=True, exist_ok=True)
                (Path(temporary) / name).replace(target)


def _worker_command(*, repo, journal, root, label, instance, deadline, commit, settings, kind, branch, cycle, harness):
    options = dict(
        root=root, minase=harness, cycles_dir=label, base_cycles_dir=kind["base_cycles_dir"],
        machine="vast", vast_instance=instance, generation_commit=commit, trainer_commit=commit,
        deadline=datetime.fromtimestamp(deadline, timezone.utc).isoformat(), branch_from=kind["branch_from"],
        first_cycle=cycle, last_cycle=cycle, generation_seed_offset=branch.generation_seed_offset,
        train_seed_base=branch.train_seed_base, cycle_minutes=kind["estimated_branch_hours"] * 60 / kind["cycles_per_branch"],
        poll_seconds=60, transfer_journal=journal,
    ) | settings
    command = ["compute", "uv", "run", "--project", str(repo / "tools/train/zero"), "--frozen", "--no-sync",
               "python", "-m", "scripts.vast.zero.cycle_worker"]
    for key, value in options.items():
        command.extend(("--" + key.replace("_", "-"), str(value)))
    return command


def run_branch(*, repo, root, directory, commit, kind, branch, harness, record, notify,
               run_deadline, may_continue):
    """Return the recorded result after cleanup or leave its reservation open."""
    rental = branch.rental.copy()
    label, offer, quote = (rental[key] for key in ("label", "offer", "quote"))
    cycles = kind["cycles_per_branch"]
    first = kind["branch_from"] + 1
    initial_completed = zero_vast.completed_branch_cycles(
        root, label, first_cycle=first, cycles_per_branch=cycles,
        expected_commit=commit, expected_base_cycles_dir=kind["base_cycles_dir"],
        expected_branch_from=kind["branch_from"], expected_generation_seed_offset=branch.generation_seed_offset,
        expected_train_seed_base=branch.train_seed_base, expected_settings=branch.settings,
    )
    if initial_completed == cycles:
        final = str(root / label / f"cycle-{first + cycles - 1:04d}/train/model.onnx")
        return dict(completed_cycles=cycles, all_cycles_complete=True, final_network_path=final,
                    actual_cost_usd=0.0, destroyed=True, held_reason=None)
    start_cycle = first + initial_completed
    directory.mkdir(parents=True, exist_ok=True)
    journal_path = directory / "transfers.json"
    journal = TransferJournal(journal_path, zero_vast.TransferTracker(**rental["transfer"]))
    journal.save()
    zero_vast.verify_parent_reference(root / kind["base_cycles_dir"], expected_last_cycle=kind["branch_from"])
    archive = zero_vast.ensure_source_archive(repo_root=repo, alphazero_root=root, commit=commit)
    ok, _ = zero_vast.check_auth_and_list_instances()
    if not ok:
        reason = "Vast authentication expired"
        _safe_notify(notify, reason)
        return dict(completed_cycles=initial_completed, all_cycles_complete=False, final_network_path=None,
                    actual_cost_usd=0, destroyed=True, held_reason=reason)
    started = time.time()
    self_stop = int(min(run_deadline, started + quote["self_stop_hours"] * 3600))
    if self_stop <= started:
        raise ValueError("Vast branch has no time before self-stop")
    rental.update(started=started, self_stop=self_stop, phase="creating")
    record(rental)
    create_error = None
    try:
        with tempfile.NamedTemporaryFile(mode="w", suffix=".sh") as onstart:
            onstart.write(common.onstart_prefix(self_stop))
            onstart.flush()
            instance = common.create(str(offer["id"]), label, Path(onstart.name), IMAGE, kind["disk_gb"])
    except Exception as error:
        create_error = f"Vast create failed: {error}"
        try:
            ok, instances = zero_vast.check_auth_and_list_instances()
            matches = [item["id"] for item in instances if item.get("label") == label]
        except Exception as listing_error:
            ok, matches = False, []
            create_error += f"; instance lookup failed: {listing_error}"
        if not ok or len(matches) > 1:
            _safe_notify(notify, create_error)
            return dict(completed_cycles=initial_completed, all_cycles_complete=False, final_network_path=None,
                        actual_cost_usd=None, destroyed=False, held_reason=create_error)
        if not matches:
            return dict(completed_cycles=initial_completed, all_cycles_complete=False, final_network_path=None,
                        actual_cost_usd=0.0, destroyed=True, held_reason=create_error, transient_create_failure=True)
        instance = matches[0]
    remote = None
    reason = create_error
    count = initial_completed
    final = None
    destroyed = False
    actual = None
    jobs_started = False
    salvaged = False
    journal_error = None
    ready = False
    preserved = True
    try:
        rental.update(instance_id=instance, phase="created")
        record(rental)
        if create_error is not None:
            raise RuntimeError(create_error)
        common.wait_running(instance, 900)
        host, port = common.ssh_address(instance, 600)
        rental.update(host=host, port=port)
        record(rental)
        common.wait_ssh(instance, host, port)
        remote = Remote(host, port, journal)
        state = common.instance(instance, 60)
        deadline = min(self_stop, float(state["end_date"]))

        def remaining():
            seconds = deadline - time.time()
            if seconds <= 0:
                raise TimeoutError("Vast branch passed its deadline")
            return seconds

        runtime = root / "src" / zero_vast.ORT_ARCHIVE
        remote.shell("mkdir -p /workspace")
        remote.upload([archive, runtime, SCRIPT_DIR / "vast-setup.sh", SCRIPT_DIR / "check_outputs.py"],
                      "/workspace/", timeout=min(remaining(), 120 + (archive.stat().st_size + runtime.stat().st_size) / 250_000))
        remote.shell(shlex.join(["bash", "/workspace/vast-setup.sh", f"/workspace/{archive.name}",
                                 f"/workspace/{runtime.name}"]) + " > /workspace/setup.log 2>&1",
                     timeout=remaining())
        parent_series = kind["base_cycles_dir"] if initial_completed == 0 else label
        parent_rel = f"{parent_series}/cycle-{start_cycle - 1:04d}"
        parent = root / parent_rel
        remote_parent = f"/workspace/az/{parent_rel}"
        remote.shell(shlex.join(["mkdir", "-p", f"{remote_parent}/train", f"{remote_parent}/check"]))
        remote.upload([parent / "train/model.onnx"], f"{remote_parent}/train/", timeout=remaining())
        remote.upload([parent / "check/pytorch.json"], f"{remote_parent}/check/", timeout=remaining())
        check = shlex.join([
            "python3", "/workspace/check_outputs.py", "--source-root", "/workspace/src",
            "--net", f"{remote_parent}/train/model.onnx", "--reference",
            f"{remote_parent}/check/pytorch.json", "--out", f"/workspace/az/{label}-precheck",
            "--nn-cp-per-logit", str(branch.settings["nn_cp_per_logit"]),
        ])
        remote.shell("source /workspace/src/tools/train/zero/env.sh && " + check, timeout=remaining())
        rental["phase"] = "network_checked"
        record(rental)
        ready = True
        def cost():
            return (time.time() - started) / 3600 * offer["dph_total"] + journal.cost(offer)

        replay = zero_vast.branch_replay_upload_files(
            root, base_cycles_dir=kind["base_cycles_dir"], cycles_dir=label,
            branch_from=kind["branch_from"], start_cycle=start_cycle,
            replay_buffer_games=branch.settings["replay_buffer_games"],
        )
        replay.append(parent / "train/checkpoint.pt")
        remote.upload_replay(root, replay, timeout=remaining(), remaining_fn=remaining)
        setup_cost = cost()
        for cycle in range(start_cycle, first + cycles):
            if not may_continue():
                reason = "training interrupted"
                break
            command = _worker_command(
                repo=repo, journal=journal_path, root=root, label=label, instance=instance, deadline=deadline,
                commit=commit, settings=branch.settings, kind=kind, branch=branch, cycle=cycle, harness=harness,
            )
            rental.update(jobs_started=True, last_alive_at=time.time())
            record(rental)
            jobs_started = True
            with (directory / f"cycle-{cycle:04d}.log").open("ab") as log:
                result = subprocess.run(command, cwd=repo, stdout=log, stderr=subprocess.STDOUT, timeout=remaining())
            if result.returncode == 75:
                raise zero_vast.TransferCapExceededError("cycle transfer cap exceeded")
            try:
                journal = TransferJournal.load(journal_path)
            except Exception as error:
                journal_error = error
                raise
            remote.journal = journal
            result.check_returncode()
            ledger_path = root / f"{label}.jsonl"
            rows = [json.loads(line) for line in ledger_path.read_text().splitlines()] if ledger_path.exists() else []
            if not any(row["cycle"] == cycle and row["machine"]["vast_instance"] == instance for row in rows):
                reason = f"cycle {cycle} did not complete"
                break
            output = root / label / f"cycle-{cycle:04d}"
            for name in ("train/model.onnx", "train/summary.json", "check/pytorch.json", "selfplay/summary.json"):
                zero_vast._size(output / name)
            count += 1
            if cycle == start_cycle and zero_vast.exceeds_first_cycle_projection(
                setup_cost_usd=setup_cost, first_cycle_cost_usd=cost() - setup_cost,
                num_cycles=cycles - initial_completed, reserved_usd=quote["total_usd"],
            ):
                reason = "first-cycle cost projects above reservation"
                break
            if count == cycles:
                final = str(output / "train/model.onnx")
    except Exception as error:
        reason = str(error) or type(error).__name__
        if isinstance(error, zero_vast.TransferCapExceededError):
            preserved = False
            rental["transfer_cap_exceeded"] = True
            _safe_notify(notify, reason)
    finally:
        if journal_error is None:
            try:
                journal = TransferJournal.load(journal_path)
            except Exception as error:
                journal_error = error
        if journal_error is not None:
            journal = None
            rental["journal_corrupt"] = True
            journal_message = f"Vast instance {instance}: transfer journal unavailable: {journal_error}"
            if reason and reason != str(journal_error):
                reason = f"{reason}; {journal_message}"
            else:
                reason = journal_message
        if remote is not None:
            remote.journal = journal
        if ready and preserved and journal_error is None:
            try:
                if time.time() >= self_stop and common.instance(instance, 60)["actual_status"] not in ("stopped", "exited"):
                    _safe_notify(notify, f"Vast instance {instance}: self-stop unconfirmed")
                remote.salvage(root, directory / "salvage", label)
                salvaged = True
                rental["phase"] = "salvaged"
                record(rental)
            except Exception as error:
                if isinstance(error, zero_vast.TransferCapExceededError):
                    rental["transfer_cap_exceeded"] = True
                reason = f"Vast instance {instance}: salvage failed: {error}"
                _safe_notify(notify, reason)
        stopped_at = None
        try:
            common.stop(instance)
            stopped_at = time.time()
        except Exception as error:
            reason = f"Vast instance {instance}: stop unconfirmed: {error}"
            _safe_notify(notify, reason)
        if stopped_at is not None:
            rental["stopped_at"] = stopped_at
        try:
            record(rental)
        except Exception as error:
            _safe_notify(notify, f"Vast instance {instance}: cleanup record failed: {error}")
        if journal_error is not None:
            _safe_notify(notify, journal_message)
        if salvaged or not jobs_started:
            try:
                common.destroy(instance)
                destroyed = True
                actual = zero_vast.compute_actual_vast_cost(
                    offer, started=started, stopped_at=stopped_at, destroyed_at=time.time(),
                    disk_gb=kind["disk_gb"], transfer_cost_usd=quote["transfer_cap_usd"] if journal_error is not None else journal.cost(offer),
                )
                rental.update(phase="destroyed", actual_cost_usd=actual)
                record(rental)
            except Exception as error:
                reason = f"Vast instance {instance}: deletion or settlement unconfirmed: {error}"
                _safe_notify(notify, reason)
    return dict(completed_cycles=count, all_cycles_complete=final is not None, final_network_path=final,
                actual_cost_usd=actual, destroyed=destroyed, held_reason=reason)
