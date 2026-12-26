"""Parent artifacts and budget limits for rented AlphaZero training."""
from dataclasses import dataclass
from fractions import Fraction
from itertools import chain
import json
import math
import os
import re
from pathlib import Path
import shutil
import subprocess
import tempfile

from ..common import common

ORT_ARCHIVE = "onnxruntime-linux-x64-gpu_cuda13-1.31.1.tgz"
MANIFEST = "reference-manifest.json"


def _reject_symlinks(root):
    if not root.is_dir():
        raise ValueError(f"missing directory: {root}")
    for path in chain((root,), root.rglob("*")):
        if path.is_symlink():
            raise ValueError(f"unexpected symlink: {path}")


def _digest(path):
    if not path.is_file():
        raise ValueError(f"missing regular file: {path}")
    try:
        return common.file_sha256(path)
    except OSError as error:
        raise ValueError(f"unreadable file: {path}") from error


def _relative(value):
    path = Path(value)
    if not path.parts or path.is_absolute() or ".." in path.parts:
        raise ValueError(f"invalid relative path: {value}")
    return path


def _training_files(summary, folder):
    names = summary["training_files"]
    if (not isinstance(names, list) or not names or any(
        not isinstance(name, str) or not re.fullmatch(r"chunk-[0-9]{5}\.mnsd", name)
        for name in names
    ) or len(set(names)) != len(names)):
        raise ValueError(f"invalid replay training files: {folder}")
    return names


def _selfplay_files(folder):
    try:
        summary = json.loads((folder / "summary.json").read_text(encoding="utf-8"))
        chunks = summary["chunks"]
        if type(chunks) is not int or chunks < 1:
            raise ValueError(f"invalid chunk count: {folder}")
        names = {"summary.json", "config.json", *_training_files(summary, folder)}
        names.update(f"chunk-{i:05d}.{suffix}" for i in range(chunks) for suffix in ("json", "mnsd"))
        return sorted({*(folder / name for name in names), *folder.glob("chunk-*.mnsd"),
                       *folder.glob("chunk-*.json")})
    except (OSError, KeyError, TypeError) as error:
        raise ValueError(f"invalid selfplay summary: {folder}") from error


def prepare_parent_reference(*, alphazero_root: Path, source_series="cycles-rl2-az",
                             parent_run_dir: Path, target_base_dir="cycles-loop-rl3-base",
                             last_cycle=100, expected_last_cycle: int | None = None) -> dict:
    source = alphazero_root / _relative(source_series)
    target = alphazero_root / _relative(target_base_dir)
    _reject_symlinks(source)
    _reject_symlinks(parent_run_dir)
    if last_cycle < 1 or target.exists() or target.is_symlink():
        raise ValueError(f"invalid reference destination or cycle count: {target}")
    if expected_last_cycle is not None and last_cycle != expected_last_cycle:
        raise ValueError("unexpected parent reference last cycle")
    linked = {}
    for cycle in range(1, last_cycle + 1):
        folder = source / f"cycle-{cycle:04d}/selfplay"
        for path in _selfplay_files(folder):
            linked[path.relative_to(source)] = path
    final = Path(f"cycle-{last_cycle:04d}")
    copied = {final / name: parent_run_dir / name for name in (
        "train/checkpoint.pt", "train/model.onnx", "train/summary.json", "check/pytorch.json",
    )}
    workstation = parent_run_dir / "check-workstation"
    if not (workstation / "summary.json").is_file():
        raise ValueError(f"missing workstation check summary: {workstation}")
    for path in sorted(workstation.rglob("*")):
        relative = path.relative_to(workstation)
        if path.is_file() and "trt-cache" not in relative.parts:
            destination = final / "check" / relative
            if destination in copied:
                raise ValueError(f"duplicate check output: {destination}")
            copied[destination] = path
    files = linked | copied
    digests = {str(key): _digest(path) for key, path in files.items()}
    manifest = {"last_cycle": last_cycle, "files": digests}
    with tempfile.TemporaryDirectory(dir=target.parent, prefix=".parent-") as temporary:
        staging = Path(temporary) / "reference"
        for relative, path in files.items():
            destination = staging / relative
            destination.parent.mkdir(parents=True, exist_ok=True)
            if relative in linked:
                os.link(path, destination)
            else:
                shutil.copyfile(path, destination)
        _reject_symlinks(staging)
        for relative, path in files.items():
            expected = digests[str(relative)]
            if _digest(path) != expected or _digest(staging / relative) != expected:
                raise ValueError(f"SHA-256 mismatch: {relative}")
        (staging / MANIFEST).write_text(json.dumps(manifest, indent=2) + "\n", encoding="utf-8")
        staging.rename(target)
    return manifest


def verify_parent_reference(target_dir: Path, *, expected_last_cycle: int | None = None) -> dict:
    _reject_symlinks(target_dir)
    try:
        manifest = json.loads((target_dir / MANIFEST).read_text(encoding="utf-8"))
        files = manifest["files"]
        last_cycle = manifest["last_cycle"]
        if type(last_cycle) is not int or last_cycle < 1 or not isinstance(files, dict):
            raise ValueError("invalid reference manifest")
        if expected_last_cycle is not None and last_cycle != expected_last_cycle:
            raise ValueError("unexpected parent reference last cycle")
        final = f"cycle-{last_cycle:04d}"
        required = {f"{final}/{name}" for name in (
            "train/checkpoint.pt", "train/model.onnx", "train/summary.json", "check/pytorch.json",
            "check/summary.json",
        )}
        for cycle in range(1, last_cycle + 1):
            folder = target_dir / f"cycle-{cycle:04d}/selfplay"
            required.update(str(path.relative_to(target_dir)) for path in _selfplay_files(folder))
        if required - files.keys():
            raise ValueError("required files missing from reference manifest")
        for relative, expected in files.items():
            if _digest(target_dir / _relative(relative)) != expected:
                raise ValueError(f"SHA-256 mismatch: {relative}")
        return manifest
    except (OSError, KeyError, TypeError) as error:
        raise ValueError(f"invalid reference manifest: {target_dir}") from error


@dataclass(frozen=True)
class TransferEstimate:
    upload_bytes_cap: int
    download_bytes_cap: int


def _size(path):
    if path.is_symlink() or not path.is_file():
        raise ValueError(f"missing regular file: {path}")
    with path.open("rb") as source:
        return os.fstat(source.fileno()).st_size


def ensure_source_archive(*, repo_root: Path, alphazero_root: Path, commit: str) -> Path:
    """Reuse a nonempty regular archive or atomically publish a complete tar from Git."""
    if not isinstance(commit, str) or not re.fullmatch(r"[0-9a-f]{40}", commit):
        raise ValueError(f"invalid source commit: {commit!r}")
    if alphazero_root.is_symlink() or not alphazero_root.is_dir():
        raise ValueError(f"missing regular AlphaZero directory: {alphazero_root}")
    src_dir = alphazero_root / "src"
    if src_dir.is_symlink():
        raise ValueError(f"source directory is a symbolic link: {src_dir}")
    try:
        src_dir.mkdir(exist_ok=True)
    except FileExistsError as error:
        raise ValueError(f"source directory is not a directory: {src_dir}") from error

    archive = src_dir / f"minase-{commit}.tar"
    if archive.is_symlink() or archive.exists():
        if _size(archive) <= 0:
            raise ValueError(f"empty source archive: {archive}")
        return archive

    fd, name = tempfile.mkstemp(dir=src_dir, prefix=f".minase-{commit}-")
    temporary = Path(name)
    try:
        os.close(fd)
        os.chmod(temporary, 0o644)
        subprocess.run(
            ["git", "-C", str(repo_root), "archive", "--format=tar", "-o",
             str(temporary.absolute()), f"{commit}^{{commit}}"],
            timeout=600, capture_output=True, check=True,
        )
        if _size(temporary) <= 0:
            raise ValueError(f"empty source archive for commit: {commit}")
        temporary.replace(archive)
    except subprocess.SubprocessError as error:
        stderr = error.stderr.decode(errors="replace").strip() if error.stderr else ""
        raise ValueError(f"git archive failed for {commit}: {error}\n{stderr}".rstrip()) from error
    finally:
        temporary.unlink(missing_ok=True)
    return archive


def replay_upload_files(base, branch_from, replay_buffer_games):
    selected = []
    for cycle in range(branch_from, 0, -1):
        folder = base / f"cycle-{cycle:04d}/selfplay"
        summary = json.loads((folder / "summary.json").read_text(encoding="utf-8"))
        games = summary["games"]
        if type(games) is not int or games < 1:
            raise ValueError(f"invalid replay game count: {folder}")
        if games > replay_buffer_games:
            if cycle == branch_from:
                raise ValueError("newest cycle exceeds replay cap")
            break
        selected.extend(folder / name for name in _training_files(summary, folder))
        replay_buffer_games -= games
        if not replay_buffer_games:
            break
    return selected


def estimate_transfer_bytes(*, alphazero_root: Path, base_cycles_dir: str, branch_from: int,
                            num_cycles: int, replay_buffer_games: int, commit: str) -> TransferEstimate:
    base = alphazero_root / _relative(base_cycles_dir)
    parent = base / f"cycle-{branch_from:04d}"
    try:
        upload = sum(map(_size, replay_upload_files(base, branch_from, replay_buffer_games)))
        upload += sum(_size(parent / name) for name in (
            "train/checkpoint.pt", "train/model.onnx", "check/pytorch.json",
        ))
        upload += sum(_size(alphazero_root / "src" / name) for name in (
            f"minase-{commit}.tar", ORT_ARCHIVE,
        ))
        upload += sum(_size(Path(__file__).with_name(name)) for name in ("vast-setup.sh", "check_outputs.py"))
        download = sum(_size(path) for name in ("selfplay", "train", "check")
                       for path in (parent / name).rglob("*") if not path.is_dir())
    except (OSError, KeyError, TypeError) as error:
        raise ValueError(f"cannot estimate transfer bytes: {error}") from error
    return TransferEstimate(2 * upload, 2 * download * num_cycles)


@dataclass(frozen=True)
class ReservationQuote:
    max_runtime_hours: float
    self_stop_hours: float
    compute_usd: float
    transfer_cap_usd: float
    stopped_disk_7d_usd: float
    total_usd: float


def compute_reservation(offer, *, estimated_branch_hours, disk_gb=100,
                        upload_bytes_cap, download_bytes_cap):
    runtime = 2 * estimated_branch_hours
    stop = runtime - 0.5
    if not math.isfinite(runtime) or stop <= 0:
        raise ValueError("self-stop time must be positive")
    compute = offer["dph_total"] * runtime
    transfer = (upload_bytes_cap / 1e9 * offer["inet_down_cost"]
                + download_bytes_cap / 1e9 * offer["inet_up_cost"])
    disk = disk_gb * offer["storage_cost"] / 720 * 168
    if any(not math.isfinite(cost) or cost < 0 for cost in (compute, transfer, disk)):
        raise ValueError("invalid Vast pricing")
    return ReservationQuote(runtime, stop, compute, transfer, disk, compute + transfer + disk)


def select_offers(offers, *, available_budget_usd, estimated_branch_hours, disk_gb=100,
                  upload_bytes_cap, download_bytes_cap):
    selected = []
    for offer in offers:
        try:
            gpus = offer["num_gpus"]
            eligible = (
                type(gpus) is int and gpus in (1, 2, 4)
                and offer["reliability2"] > 0.98
                and offer["verification"] == "verified" and offer["rentable"] is True
                and offer["direct_port_count"] >= 1 and offer["cuda_max_good"] >= 13
                and int(str(offer["driver_version"]).split(".")[0]) >= 580
                and offer["disk_space"] >= disk_gb and offer["cpu_cores_effective"] >= 8 * gpus
                and offer["cpu_ram"] >= 32 * 1024 * gpus and offer["pcie_bw"] >= 20
                and offer["gpu_ram"] >= 16000 and offer["compute_cap"] >= 800
                and offer["dlperf"] >= 64
                and offer["duration"] >= 2 * estimated_branch_hours * 3600
            )
            numeric = [offer[key] for key in (
                "id", "reliability2", "direct_port_count", "cuda_max_good", "disk_space",
                "cpu_cores_effective", "cpu_ram", "pcie_bw", "duration", "dph_total",
                "gpu_ram", "compute_cap", "dlperf",
                "storage_cost", "inet_down_cost", "inet_up_cost",
            )] + [offer.get("inet_down", 0), offer.get("inet_up", 0)]
            if not eligible or not all(type(n) in (int, float) and math.isfinite(n) for n in numeric):
                continue
            if offer["dph_total"] <= 0 or min(offer[key] for key in (
                "storage_cost", "inet_down_cost", "inet_up_cost",
            )) < 0:
                continue
            quote = compute_reservation(offer, estimated_branch_hours=estimated_branch_hours,
                                        disk_gb=disk_gb, upload_bytes_cap=upload_bytes_cap,
                                        download_bytes_cap=download_bytes_cap)
        except (KeyError, ValueError, TypeError, OverflowError):
            continue
        if quote.total_usd <= available_budget_usd:
            selected.append((offer, quote))
    return sorted(selected, key=lambda item: (
        item[0]["dph_total"], -(item[0].get("inet_down", 0) + item[0].get("inet_up", 0)),
        item[0]["id"],
    ))


class TransferCapExceededError(RuntimeError):
    pass


@dataclass
class TransferTracker:
    upload_bytes_cap: int
    download_bytes_cap: int
    uploaded: int = 0
    downloaded: int = 0

    def __post_init__(self):
        for name in ("upload_bytes_cap", "download_bytes_cap", "uploaded", "downloaded"):
            value = getattr(self, name)
            if type(value) is not int or value < 0:
                raise ValueError(f"{name} must be a nonnegative integer")
        if self.uploaded > self.upload_bytes_cap or self.downloaded > self.download_bytes_cap:
            raise ValueError("transfer totals exceed caps")

    def record_upload(self, n):
        self.uploaded = self._record(self.uploaded, n, self.upload_bytes_cap, "upload")

    def record_download(self, n):
        self.downloaded = self._record(self.downloaded, n, self.download_bytes_cap, "download")

    @staticmethod
    def _record(current, n, cap, direction):
        if type(n) is not int or n < 0:
            raise ValueError("transfer size must be a nonnegative integer")
        if current + n > cap:
            raise TransferCapExceededError(f"{direction} cap exceeded: {current + n} > {cap}")
        return current + n


def exceeds_first_cycle_projection(*, setup_cost_usd, first_cycle_cost_usd, num_cycles, reserved_usd):
    setup, cycle, reserved = map(lambda value: Fraction(str(value)),
                                 (setup_cost_usd, first_cycle_cost_usd, reserved_usd))
    return setup + cycle * num_cycles > reserved


def run_label_prefix(run_name):
    return f"minase-loop-{run_name}-"


def branch_label(run_name, branch_id):
    return run_label_prefix(run_name) + branch_id


def is_run_instance_label(label: str | None, run_name: str) -> bool:
    if not isinstance(label, str):
        return False
    return (
        label in (branch_label(run_name, "control-1"), branch_label(run_name, "control-2"))
        or re.fullmatch(rf"{re.escape(run_label_prefix(run_name))}b[0-9]{{4,}}", label) is not None
    )


def compute_actual_vast_cost(offer: dict, *, started: float, stopped_at: float | None,
                             destroyed_at: float, disk_gb: int, transfer_cost_usd: float) -> float:
    if stopped_at is None:
        running_seconds = max(0.0, destroyed_at - started)
        stopped_seconds = 0.0
    else:
        clamped = max(started, min(stopped_at, destroyed_at))
        running_seconds = clamped - started
        stopped_seconds = max(0.0, destroyed_at - clamped)
    return (running_seconds / 3600 * offer["dph_total"]
            + stopped_seconds / 3600 * (disk_gb * offer["storage_cost"] / 720)
            + transfer_cost_usd)


def check_auth_and_list_instances(*, call_fn=common.call):
    try:
        result = json.loads(call_fn(60, "show", "instances", "--raw"))
    except common.AuthenticationExpired:
        return False, []
    if not isinstance(result, list) or not all(isinstance(item, dict) for item in result):
        raise ValueError("expected Vast instance list")
    return True, result


@dataclass(frozen=True)
class ReconcileOutcome:
    all_destroyed: bool
    remaining_ids: tuple[int, ...]


def reconcile_run_instances(*, run_name, instances, salvage_fn, destroy_fn, notify_fn):
    remaining = []
    for instance in instances:
        if not is_run_instance_label(instance.get("label"), run_name):
            continue
        instance_id = instance["id"]
        try:
            salvage_fn(instance)
            destroy_fn(instance_id)
        except Exception as error:
            remaining.append(instance_id)
            notify_fn(f"Vast instance {instance_id}: {error}")
    return ReconcileOutcome(not remaining, tuple(remaining))
