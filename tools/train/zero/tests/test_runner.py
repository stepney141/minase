"""実行器の契約を指示書brief-rl-runner.mdとdocs/plans/archived/alphazero-rl.mdから固定する。

対局数、較正、リプレイバッファの順序、開始の境界は独立した具体例で検証する。外部との境界には
一時ディレクトリを借りた機械に見立てたRemoteを使い、実ファイルで再開と転送を確かめる。
照合のシェルは外部コマンドだけを小さな実行ファイルへ置き換えて実際に走らせる。
台帳の欠落とチェックポイントの置き換え競合はbrief-rl-runner-fix.mdの契約に従う。
docs/plans/archived/zero-recipe-precedents.mdの局数によるリプレイバッファ、生成と学習のコミットの分離、一括転送を検証する。
機械の種類と複数GPUの契約はphase3a.mdとdocs/plans/archived/alphazero-multi-gpu.mdに従う。
docs/plans/alphazero-rl-gpu-speedup.mdに従い、一括受信の確定順、遠隔監視、送信の照合の再利用を検証する。
"""

from contextlib import redirect_stdout
from dataclasses import replace
from datetime import UTC, datetime, timedelta
import errno
import hashlib
import io
import json
import os
from pathlib import Path
import runpy
import select
import shlex
import shutil
import socket
import subprocess
import sys
import tempfile
import time
from types import SimpleNamespace
import unittest
from unittest.mock import patch

from minase_zero.__main__ import main
from minase_zero import runner as runner_module
from minase_zero.runner import (
    GenerationLaunchSettingsError, Options, Remote, RemotePaths, Runner, Trace, append_cycle, can_start,
    chunk_files, game_counts, parse_balance,
    publish_network, receive, receive_many, resignation, seed_registration, send, summaries, replay_buffer,
    load_vast_common, machine_info,
)
from tests.cli import assert_cli_error, invoke_main


FIXTURE = "/content/src/crates/minase/tests/fixtures/nn-positions.jsonl"
VAST_FIXTURE = "/workspace/src/crates/minase/tests/fixtures/nn-positions.jsonl"
GENERATION_COMMIT = "a" * 40
TRAINER_COMMIT = "b" * 40
NOW = datetime(2026, 10, 29, 1, 0, tzinfo=UTC)


def write(path: Path, content: bytes) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_bytes(content)


def write_json(path: Path, value: dict) -> None:
    write(path, (json.dumps(value) + "\n").encode())


def digest(path: Path) -> str:
    return hashlib.sha256(path.read_bytes()).hexdigest()


def colab_remote(session):
    remote = Remote(session, colab_config=Path(f"/tmp/colab-cfg-{session}.json"))
    remote.connect("colab", None)
    return remote


def local_shell(root, script, timeout, input_text=None):
    result = subprocess.run(["bash", "-e", "-c", script], cwd=root, input=input_text,
                            capture_output=True, text=True, timeout=timeout)
    if result.returncode != 0:
        raise RuntimeError(result.stderr)
    return result.stdout

def local_ssh(work, remote_work="/content/az", *, environment=None, env=None):
    """Run the remote command locally, changing only its workdir and sourced environment."""
    run = subprocess.run

    def execute(argv, **kwargs):
        command = shlex.split(argv[-1])
        command[-1] = command[-1].replace(
            f"cd {remote_work}\n", f"cd {shlex.quote(str(work))}\n",
        )
        if environment is not None:
            source, local = environment
            command[-1] = command[-1].replace(f"source {source}/env.sh", f"source {shlex.quote(str(local))}")
        return run(command, cwd=work.parent, env=env, **{**kwargs, "timeout": min(kwargs["timeout"], 10)})

    return execute


def wait_for_file(path):
    deadline = time.monotonic() + 10
    while not path.is_file():
        if time.monotonic() >= deadline:
            raise AssertionError(f"job did not create {path}")
        time.sleep(0.01)


def run_remote_poll(root, command, _timeout, input_text, *, sleeps, after_sleep):
    """Execute the real remote polling program with a clock advanced by its sleep requests."""
    _, _, program, *arguments = shlex.split(command)
    if arguments[1]:
        arguments[1] = str(root / arguments[1])
    now = 100.0

    def sleep(seconds):
        nonlocal now
        sleeps.append(seconds)
        if len(sleeps) > 3:
            raise AssertionError("polling did not return after the expected event")
        now += seconds
        after_sleep()

    def status(argv, **kwargs):
        return subprocess.run(argv, cwd=root, timeout=2, **kwargs)

    modules = {
        "time": SimpleNamespace(monotonic=lambda: now, sleep=sleep),
        "subprocess": SimpleNamespace(run=status, PIPE=subprocess.PIPE),
    }
    with (patch.dict(sys.modules, modules), patch.object(sys, "argv", ["-c", *arguments]),
          patch.object(sys, "stdin", io.StringIO(input_text)), redirect_stdout(io.StringIO()) as stdout):
        exec(compile(program, "<remote polling program>", "exec"), {})
    return stdout.getvalue()


class FakeRemote:
    """転送と起動だけを置き換え、NAS側の確定処理は実物で検証する。"""

    def __init__(self, root: Path):
        self.root = root
        self.trace = None
        self.source_files = {FIXTURE, VAST_FIXTURE}
        self.existence_checks = []
        self.uploads = []
        self.upload_batches = []
        self.hash_batches = []
        self.digest_batches = []
        self.download_batches = []
        self.downloads = []
        self.copies = []
        self.removals = []
        self.hashes = []
        self.starts = []
        self.states = {}
        self.waits = []
        self.balances = [100.0, 98.0, 98.0, 96.0]
        self.machine_calls = 0
        self.hardware = {"gpu": "NVIDIA L4", "gpu_memory_mib": 23034, "gpu_count": 1,
                         "cpu": "Test CPU", "nproc": 12, "cpus_available": 12}
        self.corrupt = False
        self.on_start = None
        self.on_download = None

    def connect(self, kind, vast_instance):
        self.kind = kind
        self.vast_instance = vast_instance
        self.paths = RemotePaths(kind)
        self.verified = {}

    def exists(self, relative):
        self.existence_checks.append(relative)
        if Path(relative).is_absolute():
            return relative in self.source_files
        return (self.root / relative).is_file()

    def files(self, relative):
        return self._file_names(relative)

    def _file_names(self, relative):
        path = self.root / relative
        return sorted(p.name for p in path.iterdir() if p.is_file()) if path.exists() else []

    def sha256(self, relative):
        self.hashes.append(relative)
        return digest(self.root / relative)

    def size(self, relative):
        return (self.root / relative).stat().st_size

    def missing(self, files):
        return [name for name in files if not (self.root / name).is_file()]

    def sha256_many(self, files, timeout):
        self.hash_batches.append((files, timeout))
        return {name: digest(self.root / name) for name in files}

    def digests(self, files, timeout):
        self.digest_batches.append((files, timeout))
        return {name: (digest(self.root / name), (self.root / name).stat().st_size) for name in files}

    def copy(self, source, target):
        self.copies.append((source, target))
        shutil.copyfile(self.root / source, self.root / target)

    def remove(self, relative):
        self.removals.append(relative)
        (self.root / relative).unlink(missing_ok=True)

    def upload(self, root, files, timeout):
        self.upload_batches.append((files, timeout))
        for relative in files:
            self.uploads.append(relative)
            write(self.root / relative, b"corrupt" if self.corrupt else (root / relative).read_bytes())

    def download(self, relative, target, timeout):
        self.downloads.append(relative)
        if self.on_download is not None:
            self.on_download(relative, target)
        write(target, b"corrupt" if self.corrupt else (self.root / relative).read_bytes())

    def download_many(self, files, target, timeout):
        self.download_batches.append((files, timeout))
        for name in files:
            self.download(name, target / name, timeout)

    def usage(self):
        if self.kind != "colab":
            raise AssertionError("vast must not query a balance")
        return self.balances.pop(0)

    def machine(self):
        self.machine_calls += 1
        info = {**self.hardware, "kind": self.kind}
        if self.kind == "vast":
            info["vast_instance"] = self.vast_instance
        return info

    def shell(self, script, timeout):
        if script != "date +%s.%N":
            raise AssertionError(f"unexpected script: {script}")
        return "1700000000.123456789\n"

    def clock(self, stem):
        return Remote.clock(self, stem)

    def _state(self, stem):
        if stem in self.states:
            state = self.states[stem]
            return state.pop(0) if isinstance(state, list) else state
        if self.exists(stem + ".exit"):
            return int((self.root / (stem + ".exit")).read_text())
        return "new"

    def status(self, stem):
        with Trace.span(self.trace, "status", stem, result=None) as fields:
            state = self._state(stem)
            fields["result"] = state
            return state

    def wait(self, stem, watch, known, seconds):
        self.waits.append((stem, watch, known, seconds))
        with Trace.span(self.trace, "status", stem, result=None) as fields:
            state = self._state(stem)
            names = self._file_names(watch) if watch is not None else []
            fields["result"] = state
            return state, names

    def start(self, stem, body, stdout, stderr):
        with Trace.span(self.trace, "start", stem):
            self.starts.append((stem, body, stdout, stderr))
            write(self.root / stdout, b"process log\n")
            write(self.root / stderr, b"process log\n")
            if self.on_start is None:
                raise AssertionError("test must define the remote job's outputs")
            code = self.on_start(stem, body)
            write(self.root / (stem + ".exit"), f"{code}\n".encode())


class RunnerCase(unittest.TestCase):
    def setUp(self):
        temporary = tempfile.TemporaryDirectory(prefix="minase-rl-runner-")
        self.addCleanup(temporary.cleanup)
        self.directory = Path(temporary.name)
        self.root = self.directory / "nas"
        self.root.mkdir()
        self.remote_root = self.directory / "colab"
        self.remote_root.mkdir()
        self.remote = FakeRemote(self.remote_root)
        self.reference = self.directory / "trial.json"
        write_json(self.reference, {"games": 20, "training_positions": 2000})
        self.options = Options(
            root=self.root, nn_cp_per_logit=850.5, machine="colab", vast_instance=None, session="test-session",
            colab_config=self.directory / "colab-sessions.json",
            generation_commit=GENERATION_COMMIT,
            cycles_dir=Path("cycles"), base_cycles_dir=Path("cycles"), branch_from=0,
            trainer_commit=TRAINER_COMMIT, first_cycle=1, last_cycle=1,
            deadline=NOW + timedelta(hours=8), cycle_minutes=40, cycle_cu=2,
            start_position="initial", generation_seed_offset=0,
            target_positions=1000, chunks=2, simulations=32, threads_per_gpu=6, games_per_thread=4,
            replay_buffer_games=1000, batch_size=256, micro_batch_size=256,
            lr=0.01, lr_schedule="constant", sample_multiplier=1,
            momentum=0.9, weight_decay=0.0001, weight_decay_targets="all",
            clip_grad_norm=10, value_lambda=0.333, precision="bf16", checkpoint_steps=200,
            train_seed_base=123, minase=self.directory / "minase", poll_seconds=60,
            cycle1_reference_summary=self.reference,
        )
        executable = """#!/usr/bin/env python3
import json, pathlib, sys
args = sys.argv[1:]
if args == ['data', 'teacher-stats', '--help']:
    sys.exit(0)
elif (args[:2] == ['data', 'teacher-stats'] and len(args) > 2
      and all(pathlib.Path(name).is_file() for name in args[2:])):
    print(json.dumps({'files': args[2:], 'game_length_plies': {'p50': 100, 'p90': 120, 'p99': 140}}))
else:
    sys.exit(2)
"""
        write(self.options.minase, executable.encode())
        self.options.minase.chmod(0o755)
        self.runner = Runner(self.options, self.remote)
        self.addCleanup(self.remote.trace.close)
        write(self.root / "cycles/cycle-0000/model.onnx", b"initial network")
        write(self.root / "cycles/cycle-0000/checkpoint.pt", b"initial checkpoint")
        clock = patch("minase_zero.runner.datetime")
        self.clock = clock.start()
        self.addCleanup(clock.stop)
        self.clock.now.return_value = NOW
        self.clock.fromisoformat.side_effect = datetime.fromisoformat
        self.clock.side_effect = datetime

    def summary(self, cycle, kind, data):
        path = self.root / f"cycles/cycle-{cycle:04d}/{kind}/summary.json"
        write_json(path, data)
        return path

    def arguments(self):
        return ["run-cycles", "--root", str(self.root), "--machine", "colab", "--session", "l4-one",
                "--colab-config", str(self.directory / "colab-sessions.json"),
                "--cycles-dir", "cycles", "--base-cycles-dir", "cycles", "--branch-from", "0",
                "--start-position", "initial", "--generation-seed-offset", "0",
                "--generation-commit", GENERATION_COMMIT, "--trainer-commit", TRAINER_COMMIT,
                "--first-cycle", "1", "--last-cycle", "3", "--deadline", "2026-10-29T12:00:00+09:00",
                "--cycle-minutes", "40", "--cycle-cu", "2", "--target-positions", "1000000",
                "--chunks", "20", "--simulations", "32", "--threads-per-gpu", "6", "--games-per-thread", "4",
                "--replay-buffer-games", "1500000", "--batch-size", "256", "--micro-batch-size", "256",
                "--lr", "0.01", "--lr-schedule", "constant", "--sample-multiplier", "1",
                "--momentum", "0.9", "--nn-cp-per-logit", "850.5",
                "--weight-decay", "0.0001", "--weight-decay-targets", "all",
                "--clip-grad-norm", "10", "--value-lambda", "0.333",
                "--precision", "bf16", "--checkpoint-steps", "200", "--train-seed-base", "123",
                "--minase", str(self.options.minase), "--poll-seconds", "60",
                "--cycle1-reference-summary", str(self.reference)]

    def execute(self, options):
        self._active_options = options
        Runner(options, self.remote).run()


class CalculationTests(RunnerCase):
    def test_game_counts_round_up_total_and_chunk_sizes(self):
        for games, positions, target, chunks, expected in (
            (3, 100, 1001, 4, (31, 8)), (100, 12000, 1000000, 20, (8334, 417)),
        ):
            with self.subTest(games=games, target=target):
                write_json(self.reference, {"games": games, "training_positions": positions})
                self.assertEqual(game_counts(self.reference, target, chunks), expected)

    def test_zero_or_negative_reference_is_rejected(self):
        for games, positions in ((0, 100), (10, 0), (-1, 100)):
            with self.subTest(games=games, positions=positions):
                write_json(self.reference, {"games": games, "training_positions": positions})
                with self.assertRaises(ValueError):
                    game_counts(self.reference, 1000, 20)

    def test_resignation_starts_at_zero_and_applies_all_past_cycles_in_order(self):
        self.assertEqual(resignation(self.options, 1), {
            "threshold": 0.0, "estimates": [0.10] * 64, "games": 0,
        })
        self.summary(1, "selfplay", {"resign_calibration_games": [
            {"game": 1, "result": "white", "min_value_black": 1, "min_value_white": 0.04},
        ]})
        self.summary(2, "selfplay", {"resign_calibration_games": [
            {"game": 1, "result": "black", "min_value_black": 1, "min_value_white": 0},
        ]})
        report = resignation(self.options, 3)
        self.assertEqual(report["games"], 2)
        self.assertEqual(report["threshold"], 0)
        decay = 4999 / 5000
        for index, estimate in enumerate(report["estimates"]):
            expected = (0.10 * decay + (1 / 5000 if index >= 7 else 0)) * decay
            self.assertAlmostEqual(estimate, expected, delta=1e-15)

    def test_replay_buffer_respects_game_cap_and_keeps_summary_order(self):
        # 新しい順の合計は250、400、500局。局面数は選択に使わない。
        by_cycle = {}
        for cycle, games in ((1, 100), (2, 150), (3, 250)):
            names = ["chunk-00001.mnsd", "chunk-00000.mnsd"]
            self.summary(cycle, "selfplay", {"games": games, "training_positions": 1,
                                              "training_files": names})
            by_cycle[cycle] = [f"cycles/cycle-{cycle:04d}/selfplay/{name}" for name in names]
        for cap, cycles in ((250, [3]), (399, [3]), (400, [2, 3]), (499, [2, 3]),
                            (500, [1, 2, 3]), (1000, [1, 2, 3])):
            with self.subTest(cap=cap):
                files = [name for cycle in cycles for name in by_cycle[cycle]]
                self.assertEqual(replay_buffer(self.options, 3, cap), (cycles, files, by_cycle[3]))
        self.assertEqual(replay_buffer(self.options, 1, 1000), ([1], by_cycle[1], by_cycle[1]))
        with self.assertRaisesRegex(ValueError, "latest cycle"):
            replay_buffer(self.options, 3, 249)

    def test_replay_buffer_rejects_paths_outside_generation_output(self):
        self.summary(1, "selfplay", {"games": 1, "training_files": ["../../outside.mnsd"]})
        with self.assertRaisesRegex(ValueError, "training file"):
            replay_buffer(self.options, 1, 1)

    def test_replay_buffer_rejects_invalid_game_counts(self):
        for games in (0, -1, 1.5, True):
            with self.subTest(games=games):
                self.summary(1, "selfplay", {"games": games, "training_files": ["chunk-00000.mnsd"]})
                with self.assertRaises(ValueError):
                    replay_buffer(self.options, 1, 100)

    def test_replay_buffer_does_not_read_older_cycles_when_cap_is_reached(self):
        self.summary(3, "selfplay", {"games": 100, "training_files": ["chunk-00000.mnsd"]})
        files = ["cycles/cycle-0003/selfplay/chunk-00000.mnsd"]
        self.assertEqual(replay_buffer(self.options, 3, 100), ([3], files, files))

    def test_branch_replay_buffer_and_calibration_use_the_explicit_boundary(self):
        options = replace(self.options, cycles_dir=Path("cycles-branch"), base_cycles_dir=Path("baseline"),
                          branch_from=2, first_cycle=3, last_cycle=4, cycle1_reference_summary=None)
        for directory, cycle, minimum in (("baseline", 1, 0), ("baseline", 2, 1),
                                           ("cycles-branch", 3, 0)):
            write_json(self.root / f"{directory}/cycle-{cycle:04d}/selfplay/summary.json", {
                "games": 10, "training_positions": 150, "training_files": ["chunk-00000.mnsd"],
                "resign_calibration_games": [{"game": 1, "result": "black",
                                              "min_value_black": minimum, "min_value_white": 1}],
            })
        # 同番号の反対側の集計では代用できない。
        for directory, cycle in (("cycles-branch", 1), ("cycles-branch", 2), ("baseline", 3), ("cycles", 2)):
            write_json(self.root / f"{directory}/cycle-{cycle:04d}/selfplay/summary.json", {"wrong": True})
        first = ["baseline/cycle-0001/selfplay/chunk-00000.mnsd"]
        second = ["baseline/cycle-0002/selfplay/chunk-00000.mnsd"]
        third = ["cycles-branch/cycle-0003/selfplay/chunk-00000.mnsd"]
        self.assertEqual(replay_buffer(options, 3, 29), ([2, 3], second + third, third))
        self.assertEqual(replay_buffer(options, 3, 30), ([1, 2, 3], first + second + third, third))
        self.assertEqual(game_counts(summaries(options, 2), 1000, 2), (67, 34))
        decay = 4999 / 5000
        for cycle, expected in ((3, (0.10 * decay + 1 / 5000) * decay),
                                (4, ((0.10 * decay + 1 / 5000) * decay) * decay + 1 / 5000)):
            report = resignation(options, cycle)
            self.assertEqual(report["games"], cycle - 1)
            for estimate in report["estimates"]:
                self.assertAlmostEqual(estimate, expected, delta=1e-15)
        (self.root / "baseline/cycle-0002/selfplay/summary.json").unlink()
        with self.assertRaises(FileNotFoundError):
            replay_buffer(options, 3, 30)
        with self.assertRaises(FileNotFoundError):
            resignation(options, 3)

    def test_start_accepts_equal_time_and_balance(self):
        deadline = NOW + timedelta(minutes=40)
        self.assertTrue(can_start(NOW, deadline, 40, 2, 2))
        self.assertFalse(can_start(NOW + timedelta(microseconds=1), deadline, 40, 2, 2))
        self.assertFalse(can_start(NOW, deadline, 40, 1.99, 2))

    def test_usage_requires_one_explicit_numeric_balance(self):
        self.assertEqual(parse_balance("Usage\nCurrent balance: 123.45 compute units\nConsumption: 1.54 CU/h\n"), 123.45)
        self.assertEqual(parse_balance("Current balance: 0 compute units"), 0)
        for invalid in ("", "Current balance: NaN compute units", "Current balance: -1 compute units",
                        "Balance: 12 compute units", "Current balance: 12 credits",
                        "Current balance: 1 compute units\nCurrent balance: 2 compute units"):
            with self.subTest(output=invalid), self.assertRaises(ValueError):
                parse_balance(invalid)


class StorageTests(RunnerCase):
    def test_missing_seed_ledger_is_an_error_and_creates_nothing(self):
        for parent in (self.root, self.root / "absent"):
            with self.subTest(parent=parent):
                ledger = parent / "seed-ledger.jsonl"
                with self.assertRaises(FileNotFoundError):
                    seed_registration(ledger, "cycle-0001-gen", 1000000000, 10)
                self.assertFalse(ledger.exists())
        self.assertFalse((self.root / "absent").exists())

    def test_seed_reuse_preserves_ledger_and_rejects_changed_seed_or_games(self):
        ledger = self.root / "seed-ledger.jsonl"
        ledger.touch()
        first = seed_registration(ledger, "cycle-0001-gen", 1000000000, 10)
        original = ledger.read_bytes()
        self.assertEqual(seed_registration(ledger, "cycle-0001-gen", 1000000000, 10), first)
        self.assertEqual(ledger.read_bytes(), original)
        for seed, games in ((1000000001, 10), (1000000000, 11)):
            with self.subTest(seed=seed, games=games), self.assertRaises(ValueError):
                seed_registration(ledger, "cycle-0001-gen", seed, games)
        self.assertEqual(ledger.read_bytes(), original)

    def test_seed_reuse_rejects_corrupt_ledger_without_writing(self):
        ledger = self.root / "seed-ledger.jsonl"
        existing = {
            "name": "cycle-0001-gen", "seed": 100, "games": 10, "low": 101, "high": 110,
            "registered_at": "2026-10-28T01:02:03Z",
        }
        other = {**existing, "name": "trial", "seed": 200, "low": 201, "high": 210}
        for case, matching, unrelated, reason in (
            ("unrelated low", existing, {**other, "low": 202}, "low and high"),
            ("unrelated high", existing, {**other, "high": 209}, "low and high"),
            ("unrelated timestamp", existing, {**other, "registered_at": "not a timestamp"}, "registered_at"),
            ("matching timestamp", {**existing, "registered_at": "not a timestamp"}, other, "registered_at"),
        ):
            with self.subTest(case=case):
                original = (json.dumps(matching) + "\n" + json.dumps(unrelated) + "\n").encode()
                ledger.write_bytes(original)
                with self.assertRaisesRegex(ValueError, reason):
                    seed_registration(ledger, "cycle-0001-gen", 100, 10)
                self.assertEqual(ledger.read_bytes(), original)

    def test_new_seed_rejects_overlap_with_registered_range(self):
        ledger = self.root / "seed-ledger.jsonl"
        ledger.touch()
        seed_registration(ledger, "trial", 1000000000, 10)
        before = ledger.read_bytes()
        with self.assertRaisesRegex(ValueError, "overlaps trial"):
            seed_registration(ledger, "cycle-0001-gen", 1000000009, 2)
        self.assertEqual(ledger.read_bytes(), before)

    def test_duplicate_cycle_does_not_modify_existing_lines(self):
        path = self.root / "cycles.jsonl"
        append_cycle(path, {"cycle": 1, "result": "accepted"})
        original = path.read_bytes()
        with self.assertRaises(ValueError):
            append_cycle(path, {"cycle": 1, "result": "changed"})
        self.assertEqual(path.read_bytes(), original)
        append_cycle(path, {"cycle": 2})
        self.assertEqual([json.loads(line)["cycle"] for line in path.read_text().splitlines()], [1, 2])

    def test_receive_mismatch_preserves_old_checkpoint(self):
        relative = "cycles/cycle-0001/train/checkpoint.pt"
        write(self.root / relative, b"old checkpoint")
        write(self.remote_root / relative, b"new checkpoint")
        self.remote.corrupt = True
        with self.assertRaises(ValueError):
            receive(self.remote, self.root, relative)
        self.assertEqual((self.root / relative).read_bytes(), b"old checkpoint")
        self.assertFalse((self.root / relative).with_name(".checkpoint.pt.tmp").exists())
        self.assertEqual(len(self.remote.copies), 1)
        snapshot = self.remote.copies[0][1]
        self.assertEqual(self.remote.removals, [snapshot])
        self.assertFalse((self.remote_root / snapshot).exists())
        self.assertEqual((self.remote_root / relative).read_bytes(), b"new checkpoint")

    def test_receive_timeout_assumes_two_hundred_fifty_kilobytes_per_second(self):
        for sizes, timeout in (((300_000_000, 0), 1320), ((0, 0), 120), ((1_000_000, 250_000), 125.0)):
            with self.subTest(sizes=sizes):
                files = [f"{sizes}/first.mnsd", f"{sizes}/second.json"]
                for name in files:
                    write(self.remote_root / name, name.encode())
                digests = {name: (digest(self.remote_root / name), size) for name, size in zip(files, sizes)}
                with patch.object(self.remote, "digests", return_value=digests):
                    self.assertEqual(receive_many(self.remote, self.root, files), 2)
                self.assertEqual(self.remote.download_batches[-1], (files, timeout))

    def test_receive_replacement_timeout_uses_snapshot_size(self):
        relative = "train/checkpoint.pt"
        write(self.remote_root / relative, b"a" * 1_000_000)
        stale_tmp = (self.root / relative).with_name(".checkpoint.pt.tmp")
        write(stale_tmp, b"stale-partial")
        copy = self.remote.copy
        seen_targets = []

        def copy_then_replace(source, target):
            copy(source, target)
            write(self.remote_root / relative, b"b" * 2_000_000)

        original_download = self.remote.download

        def track_download(source, target, timeout):
            seen_targets.append(Path(target))
            write(Path(target).parent / ".checkpoint.pt.XXXXXX", b"rsync-receiver-partial")
            return original_download(source, target, timeout)

        with patch.object(self.remote, "copy", side_effect=copy_then_replace), \
                patch.object(self.remote, "size", wraps=self.remote.size) as remote_size, \
                patch.object(self.remote, "download", side_effect=track_download) as download:
            self.assertTrue(receive(self.remote, self.root, relative))
        snapshot = self.remote.copies[0][1]
        remote_size.assert_called_once_with(snapshot)
        self.assertEqual(download.call_args.args[2:], (124,))
        self.assertEqual(len(seen_targets), 1)
        self.assertNotEqual(seen_targets[0], stale_tmp)
        self.assertEqual(seen_targets[0].name, "checkpoint.pt")
        self.assertEqual(seen_targets[0].parent.parent, (self.root / relative).parent)
        self.assertTrue(seen_targets[0].parent.name.startswith(".checkpoint.pt-"))
        self.assertFalse(seen_targets[0].exists())
        self.assertFalse(seen_targets[0].parent.exists())
        self.assertEqual(stale_tmp.read_bytes(), b"stale-partial")
        self.assertEqual((self.root / relative).read_bytes(), b"a" * 1_000_000)
        self.assertFalse((self.remote_root / snapshot).exists())

    def test_invalid_remote_size_does_not_commit_a_received_file(self):
        relative = "train/checkpoint.pt"
        write(self.remote_root / relative, b"checkpoint")
        remote = colab_remote("local")
        with patch.object(remote, "shell", return_value="not-an-integer\n"), \
                patch.object(self.remote, "size", side_effect=remote.size), self.assertRaises(ValueError):
            receive(self.remote, self.root, relative)
        self.assertFalse((self.root / relative).exists())
        self.assertFalse((self.root / relative).with_name(".checkpoint.pt.tmp").exists())
        self.assertEqual(self.remote.downloads, [])
        self.assertTrue(all(not (self.remote_root / name).exists() for _, name in self.remote.copies))

    def test_checkpoint_is_replaced_only_after_download_and_checksum(self):
        relative = "cycles/cycle-0001/train/checkpoint.pt"
        write(self.root / relative, b"old checkpoint")
        write(self.remote_root / relative, b"new checkpoint")

        def inspect_download(name, target):
            self.assertEqual((self.root / relative).read_bytes(), b"old checkpoint")
            self.assertEqual(target.parent.parent, (self.root / relative).parent)
            self.assertTrue(target.parent.name.startswith(".checkpoint.pt-"))
            self.assertEqual(target.name, "checkpoint.pt")

        self.remote.on_download = inspect_download
        self.assertTrue(receive(self.remote, self.root, relative))
        self.assertEqual((self.root / relative).read_bytes(), b"new checkpoint")
        self.assertFalse(receive(self.remote, self.root, relative))
        self.assertEqual(len(self.remote.downloads), 1)
        self.assertEqual(len(self.remote.copies), 2)
        self.assertEqual(self.remote.removals, [snapshot for _, snapshot in self.remote.copies])
        self.assertTrue(all(not (self.remote_root / snapshot).exists() for _, snapshot in self.remote.copies))

    def test_checkpoint_uses_one_copied_version_when_original_is_replaced(self):
        relative = "cycles/cycle-0001/train/checkpoint.pt"
        write(self.root / relative, b"old NAS checkpoint")
        write(self.remote_root / relative, b"checkpoint before replacement")
        remote_hash = self.remote.sha256

        def hash_then_replace(name):
            checksum = remote_hash(name)
            replacement = (self.remote_root / relative).with_name("checkpoint.pt.tmp")
            write(replacement, b"checkpoint after replacement")
            replacement.replace(self.remote_root / relative)
            return checksum

        with patch.object(self.remote, "sha256", side_effect=hash_then_replace):
            self.assertTrue(receive(self.remote, self.root, relative))
        self.assertEqual((self.root / relative).read_bytes(), b"checkpoint before replacement")
        self.assertEqual((self.remote_root / relative).read_bytes(), b"checkpoint after replacement")
        self.assertEqual(len(self.remote.copies), 1)
        source, snapshot = self.remote.copies[0]
        self.assertEqual(source, relative)
        self.assertNotEqual(snapshot, relative)
        self.assertEqual(Path(snapshot).parent, Path(relative).parent)
        self.assertEqual(self.remote.hashes, [snapshot])
        self.assertEqual(self.remote.downloads, [snapshot])
        self.assertEqual(self.remote.removals, [snapshot])
        self.assertFalse((self.remote_root / snapshot).exists())

    def test_download_failure_removes_snapshot_and_preserves_nas_checkpoint(self):
        relative = "cycles/cycle-0001/train/checkpoint.pt"
        write(self.root / relative, b"old checkpoint")
        write(self.remote_root / relative, b"new checkpoint")

        def fail_download(name, target):
            write(target, b"partial transfer")
            raise OSError("download failed")

        self.remote.on_download = fail_download
        with self.assertRaises(OSError):
            receive(self.remote, self.root, relative)
        self.assertEqual((self.root / relative).read_bytes(), b"old checkpoint")
        self.assertFalse((self.root / relative).with_name(".checkpoint.pt.tmp").exists())
        self.assertEqual(len(self.remote.copies), 1)
        snapshot = self.remote.copies[0][1]
        self.assertEqual(self.remote.removals, [snapshot])
        self.assertFalse((self.remote_root / snapshot).exists())

    def generation_receive_batch(self):
        out = "cycles/cycle-0001/selfplay"
        files = [f"{out}/{name}" for name in ("chunk-00000.mnsd", "chunk-00000.json",
                                              "chunk-00001.mnsd", "chunk-00001.json")]
        files.extend([out + ".out", out + ".err", out + "/summary.json"])
        for name in files:
            write(self.remote_root / name, name.encode())
        for name in files[:2]:
            write(self.root / name, name.encode())
        return files

    def assert_received_prefix(self, files, count):
        for name in files[:count]:
            self.assertEqual((self.root / name).read_bytes(), name.encode())
        for name in files[count:]:
            self.assertFalse((self.root / name).exists(), name)
        self.assertEqual(list(self.root.glob(".receive-*")), [])

    def test_immutable_file_is_never_overwritten(self):
        files = self.generation_receive_batch()
        write(self.root / files[0], b"original")
        with self.assertRaisesRegex(ValueError, f"immutable file differs: {files[0]}"):
            receive_many(self.remote, self.root, files)
        self.assertEqual((self.root / files[0]).read_bytes(), b"original")
        self.assert_received_prefix(files[1:], 1)
        self.assertEqual(self.remote.download_batches, [])

    def test_batch_receive_failure_discards_all_staged_files(self):
        files = self.generation_receive_batch()

        def interrupt(name, target):
            if name == files[3]:
                write(target, b"partial transfer")
                raise OSError("transfer interrupted")

        self.remote.on_download = interrupt
        with self.assertRaisesRegex(OSError, "transfer interrupted"):
            receive_many(self.remote, self.root, files)
        self.assert_received_prefix(files, 2)

    def test_batch_receive_checksum_failure_commits_no_new_file(self):
        files = self.generation_receive_batch()
        download = self.remote.download_many

        def corrupt(names, target, timeout):
            download(names, target, timeout)
            write(target / files[-2], b"corrupt log")

        with patch.object(self.remote, "download_many", side_effect=corrupt), \
                self.assertRaisesRegex(ValueError, f"checksum mismatch: {files[-2]}"):
            receive_many(self.remote, self.root, files)
        self.assert_received_prefix(files, 2)

    def test_batch_receive_resumes_after_rename_interruption_and_commits_marker_last(self):
        files = self.generation_receive_batch()
        sync_replace = runner_module._sync_replace
        committed = []
        retry = False

        def commit(temporary, path):
            name = path.relative_to(self.root).as_posix()
            if name == files[3] and not retry:
                raise OSError("rename interrupted")
            if name == files[-1]:
                self.assertFalse(path.exists())
                for previous in files[:-1]:
                    self.assertEqual((self.root / previous).read_bytes(), previous.encode())
            sync_replace(temporary, path)
            committed.append(name)

        with patch.object(runner_module, "_sync_replace", side_effect=commit):
            with self.assertRaisesRegex(OSError, "rename interrupted"):
                receive_many(self.remote, self.root, files)
            self.assert_received_prefix(files, 3)
            retry = True
            self.assertEqual(receive_many(self.remote, self.root, files), 4)
        self.assert_received_prefix(files, len(files))
        self.assertEqual(committed, files[2:])
        self.assertEqual([names for names, _ in self.remote.download_batches], [files[2:], files[3:]])

    def test_receive_many_retries_transient_staging_cleanup_errors(self):
        for err_no, failures, expected_sleeps in (
            (errno.ENOTEMPTY, 2, [0.5, 1.0]),
            (errno.EBUSY, 1, [0.5]),
        ):
            with self.subTest(err_no=err_no, failures=failures):
                files = [f"retry-{err_no}/chunk-00000.mnsd", f"retry-{err_no}/chunk-00000.json"]
                for name in files:
                    write(self.remote_root / name, name.encode())
                real_rmtree = shutil.rmtree
                calls = 0
                sleeps = []

                def flaky_rmtree(path, *args, **kwargs):
                    nonlocal calls
                    calls += 1
                    if calls <= failures:
                        raise OSError(err_no, os.strerror(err_no), str(path))
                    return real_rmtree(path, *args, **kwargs)

                with patch.object(runner_module.shutil, "rmtree", side_effect=flaky_rmtree), \
                        patch.object(runner_module.time, "sleep", side_effect=sleeps.append):
                    self.assertEqual(receive_many(self.remote, self.root, files), 2)
                self.assertEqual(calls, failures + 1)
                self.assertEqual(sleeps, expected_sleeps)
                for name in files:
                    self.assertEqual((self.root / name).read_bytes(), name.encode())
                self.assertEqual(list(self.root.glob(".receive-*")), [])

    def test_receive_retries_transient_staging_cleanup_error(self):
        relative = "cycle-0001/train/checkpoint.pt"
        write(self.remote_root / relative, b"checkpoint-v2")
        real_rmtree = shutil.rmtree
        calls = 0
        sleeps = []

        def flaky_rmtree(path, *args, **kwargs):
            nonlocal calls
            calls += 1
            if calls == 1:
                raise OSError(errno.EBUSY, os.strerror(errno.EBUSY), str(path))
            return real_rmtree(path, *args, **kwargs)

        with patch.object(runner_module.shutil, "rmtree", side_effect=flaky_rmtree), \
                patch.object(runner_module.time, "sleep", side_effect=sleeps.append):
            self.assertTrue(receive(self.remote, self.root, relative))
        self.assertEqual(calls, 2)
        self.assertEqual(sleeps, [0.5])
        self.assertEqual((self.root / relative).read_bytes(), b"checkpoint-v2")
        self.assertEqual(list((self.root / relative).parent.glob(".checkpoint.pt-*")), [])

    def test_receive_many_fails_fast_on_non_transient_cleanup_error_and_after_retry_exhaustion(self):
        # Non-transient EACCES must raise immediately without sleeping.
        files_perm = ["perm/chunk-00000.mnsd"]
        write(self.remote_root / files_perm[0], b"perm-data")
        sleeps_perm = []
        with patch.object(runner_module.shutil, "rmtree", side_effect=OSError(errno.EACCES, "denied")), \
                patch.object(runner_module.time, "sleep", side_effect=sleeps_perm.append):
            with self.assertRaises(OSError) as ctx:
                receive_many(self.remote, self.root, files_perm)
        self.assertEqual(ctx.exception.errno, errno.EACCES)
        self.assertEqual(sleeps_perm, [])

        # Persistent ENOTEMPTY must exhaust all 6 attempts (5 sleeps) and raise ENOTEMPTY.
        files_busy = ["persist/chunk-00000.mnsd"]
        write(self.remote_root / files_busy[0], b"persist-data")
        sleeps_busy = []
        with patch.object(runner_module.shutil, "rmtree", side_effect=OSError(errno.ENOTEMPTY, "not empty")) as rmtree_mock, \
                patch.object(runner_module.time, "sleep", side_effect=sleeps_busy.append):
            with self.assertRaises(OSError) as ctx:
                receive_many(self.remote, self.root, files_busy)
        self.assertEqual(ctx.exception.errno, errno.ENOTEMPTY)
        self.assertEqual(rmtree_mock.call_count, 6)
        self.assertEqual(sleeps_busy, [0.5, 1.0, 2.0, 4.0, 8.0])

    def test_receive_many_preserves_primary_error_when_staging_cleanup_also_fails(self):
        files = ["mask/chunk-00000.mnsd"]
        write(self.remote_root / files[0], b"good-data")
        download = self.remote.download_many

        def corrupt(names, target, timeout):
            download(names, target, timeout)
            write(target / files[0], b"bad-data")

        sleeps = []
        with patch.object(self.remote, "download_many", side_effect=corrupt), \
                patch.object(runner_module.shutil, "rmtree", side_effect=OSError(errno.ENOTEMPTY, "not empty")), \
                patch.object(runner_module.time, "sleep", side_effect=sleeps.append), \
                self.assertRaisesRegex(ValueError, f"checksum mismatch: {files[0]}"):
            receive_many(self.remote, self.root, files)
        self.assertEqual(sleeps, [0.5, 1.0, 2.0, 4.0, 8.0])

    def test_receive_fails_fast_preserves_primary_error_and_retries_midwalk_file_not_found(self):
        # Non-transient EACCES in receive() raises immediately without sleeping.
        rel_perm = "cycle-0001/train/checkpoint-perm.pt"
        write(self.remote_root / rel_perm, b"ckpt-perm")
        sleeps_perm = []
        with patch.object(runner_module.shutil, "rmtree", side_effect=OSError(errno.EACCES, "denied")), \
                patch.object(runner_module.time, "sleep", side_effect=sleeps_perm.append):
            with self.assertRaises(OSError) as ctx:
                receive(self.remote, self.root, rel_perm)
        self.assertEqual(ctx.exception.errno, errno.EACCES)
        self.assertEqual(sleeps_perm, [])

        # Primary checksum error in receive() must not be masked by staging cleanup failure.
        rel_mask = "cycle-0001/train/checkpoint-mask.pt"
        write(self.remote_root / rel_mask, b"ckpt-good")
        orig_download = self.remote.download

        def corrupt_single(source, target, timeout):
            orig_download(source, target, timeout)
            write(target, b"ckpt-corrupt")

        sleeps_mask = []
        with patch.object(self.remote, "download", side_effect=corrupt_single), \
                patch.object(runner_module.shutil, "rmtree", side_effect=OSError(errno.ENOTEMPTY, "not empty")), \
                patch.object(runner_module.time, "sleep", side_effect=sleeps_mask.append), \
                self.assertRaisesRegex(ValueError, f"checksum mismatch: {rel_mask}"):
            receive(self.remote, self.root, rel_mask)
        self.assertEqual(sleeps_mask, [0.5, 1.0, 2.0, 4.0, 8.0])

        # FileNotFoundError raised while staging itself still exists (vanished child entry) must retry, not leave staging behind.
        rel_fnf = "cycle-0001/train/checkpoint-fnf.pt"
        write(self.remote_root / rel_fnf, b"ckpt-fnf")
        real_rmtree = shutil.rmtree
        fnf_calls = 0
        sleeps_fnf = []

        def midwalk_fnf(path, *args, **kwargs):
            nonlocal fnf_calls
            fnf_calls += 1
            if fnf_calls == 1:
                raise FileNotFoundError(errno.ENOENT, "child vanished", str(Path(path) / ".nfs0001"))
            return real_rmtree(path, *args, **kwargs)

        with patch.object(runner_module.shutil, "rmtree", side_effect=midwalk_fnf), \
                patch.object(runner_module.time, "sleep", side_effect=sleeps_fnf.append):
            self.assertTrue(receive(self.remote, self.root, rel_fnf))
        self.assertEqual(fnf_calls, 2)
        self.assertEqual(sleeps_fnf, [0.5])
        self.assertEqual(list((self.root / rel_fnf).parent.glob(".checkpoint-fnf.pt-*")), [])

    def test_batch_upload_only_sends_missing_files_and_checks_every_file_once(self):
        files = ["old/chunk-00000.mnsd", "new/chunk-00000.mnsd", "new/chunk-00001.mnsd"]
        for name, size in zip(files, (1000000, 2000000, 500000)):
            write(self.root / name, b"x" * size)
        write(self.remote_root / files[0], (self.root / files[0]).read_bytes())
        with patch.object(self.remote, "exists", side_effect=AssertionError("per-file exists")), \
                patch.object(self.remote, "sha256", side_effect=AssertionError("per-file hash")):
            send(self.remote, self.root, files)
        self.assertEqual(self.remote.upload_batches, [(files[1:], 130.0)])
        self.assertEqual(self.remote.hash_batches, [(files, 130.0)])
        self.assertTrue(all((self.remote_root / name).read_bytes() == (self.root / name).read_bytes() for name in files))
        send(self.remote, self.root, files)
        self.assertEqual(len(self.remote.upload_batches), 1)
        self.assertEqual(self.remote.hash_batches, [(files, 130.0)])

    def test_batch_rejects_a_mismatch_in_any_file(self):
        files = ["old/chunk-00000.mnsd", "new/chunk-00000.mnsd", "new/chunk-00001.mnsd"]
        for name in files:
            write(self.root / name, b"expected")
            write(self.remote_root / name, b"expected")
        for name in files:
            with self.subTest(name=name):
                write(self.remote_root / name, b"corrupt")
                with self.assertRaises(ValueError):
                    send(self.remote, self.root, files)
                write(self.remote_root / name, b"expected")
        self.assertEqual(self.remote.uploads, [])
        self.assertEqual(len(self.remote.hash_batches), 3)

    def test_failed_reupload_does_not_reuse_previously_verified_digest(self):
        for previously_verified in (False, True):
            with self.subTest(previously_verified=previously_verified):
                files = [f"old/chunk-{int(previously_verified):05d}.mnsd"]
                write(self.root / files[0], b"teacher data")
                if previously_verified:
                    send(self.remote, self.root, files)
                    (self.remote_root / files[0]).unlink()
                self.remote.corrupt = True
                with self.assertRaisesRegex(ValueError, "checksum mismatch"):
                    send(self.remote, self.root, files)
                self.remote.corrupt = False
                uploads = self.remote.uploads.copy()
                with self.assertRaisesRegex(ValueError, "checksum mismatch"):
                    send(self.remote, self.root, files)
                self.assertEqual(self.remote.uploads, uploads)

    def test_generation_restore_sends_only_config_and_committed_pairs(self):
        out = "cycles/cycle-0001/selfplay"
        names = ["config.json", "chunk-00000.mnsd", "chunk-00000.json"]
        for name in [*names, "chunk-00001.mnsd", "chunk-00001.json.tmp", ".zero_selfplay.lock"]:
            write(self.root / out / name, name.encode())
        self.runner.restore_generation(out)
        self.assertEqual(self.remote.uploads, [f"{out}/{name}" for name in names])
        self.assertEqual(len(self.remote.upload_batches), 1)
        self.assertEqual(len(self.remote.hash_batches), 1)
        self.remote.uploads.clear()
        self.runner.restore_generation(out)
        self.assertEqual(self.remote.uploads, [])

    def test_chunk_without_data_file_is_rejected(self):
        with self.assertRaises(ValueError):
            chunk_files(["chunk-00000.json"])
        self.assertEqual(chunk_files(["chunk-00000.mnsd", "chunk-00000.json.tmp"]), [])

    def test_publish_network_is_read_only_and_rejects_different_existing_bytes(self):
        source = self.root / "cycles/cycle-0001/train/model.onnx"
        content = b"trained network"
        write(source, content)
        result = publish_network(self.options, 1)
        target = self.root / "nets/cycle-0001.onnx"
        self.assertEqual(result, digest(source))
        self.assertEqual(target.read_bytes(), content)
        self.assertEqual(target.stat().st_mode & 0o222, 0)
        self.assertEqual(publish_network(self.options, 1), result)
        write(source, b"different network")
        with self.assertRaises(ValueError):
            publish_network(self.options, 1)
        self.assertEqual(target.read_bytes(), content)


class GenerationLaunchSettingsTests(unittest.TestCase):
    def test_reading_launch_settings_requires_consistent_positive_integer_counts(self):
        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory) / "launch.json"
            valid = {"threads": 8, "threads_per_gpu": 4, "devices": 2}
            for overrides in (
                {"threads": 0, "devices": 0},
                {"threads": -8, "threads_per_gpu": -4},
                {"threads": 4, "devices": True},
                {"threads_per_gpu": "4"},
                {"threads": 6},
            ):
                with self.subTest(overrides=overrides):
                    write_json(path, valid | overrides)
                    with self.assertRaises(GenerationLaunchSettingsError):
                        runner_module._generation_launch_settings(path)
            write_json(path, valid)
            self.assertEqual(runner_module._generation_launch_settings(path), valid)


class GenerationTests(RunnerCase):
    def test_generation_rejects_a_different_start_position(self):
        path = self.root / self.out / "config.json"
        saved = json.loads(path.read_text())
        saved["start_position"] = "shuffled-setup"
        write_json(path, saved)
        with self.assertRaisesRegex(ValueError, "generation settings differ"):
            self.generation()

    def setUp(self):
        super().setUp()
        self.out = "cycles/cycle-0001/selfplay"
        self.summary_path = self.root / self.out / "summary.json"
        write_json(self.root / self.out / "config.json", {
            "generation_commit": GENERATION_COMMIT,
            "network_sha256": digest(self.root / "cycles/cycle-0000/model.onnx"),
            "start_position": "initial", "nn_backend": "tensorrt", "seed": 1000000000, "games": 11, "chunk_games": 5,
            "simulations": 32, "resign_threshold": 0.0,
        })
        self.saved_summary = {"target_positions": 1000, "chunks": 2, "games": 10}
        write_json(self.summary_path, self.saved_summary)
        for chunk in range(3):
            for suffix in (".mnsd", ".json"):
                write(self.root / self.out / f"chunk-{chunk:05d}{suffix}", b"committed chunk")
        for suffix in (".out", ".err"):
            write(self.root / (self.out + suffix), b"generation log")

    def generation(self):
        return self.runner.generation(1, self.out, "cycles/cycle-0000/model.onnx",
                                      1000000000, 11, 5, 0.0, 1000)

    def test_generation_ignores_chunks_after_the_target_prefix(self):
        for trailing in (True, False):
            with self.subTest(trailing=trailing):
                if not trailing:
                    for suffix in (".mnsd", ".json"):
                        (self.root / self.out / f"chunk-00002{suffix}").unlink()
                before = {path: path.read_bytes() for path in (self.root / self.out).iterdir()}
                summary, _ = self.generation()
                self.assertEqual(summary, self.saved_summary)
                self.assertEqual({path: path.read_bytes() for path in (self.root / self.out).iterdir()}, before)
                self.assertEqual(self.remote.starts, [])

    def test_generation_rejects_target_mismatch_invalid_chunks_and_games_above_the_cap(self):
        # 上限より多い塊のファイルが揃っていても、集計の塊数は上限を超えられない。
        for suffix in (".mnsd", ".json"):
            write(self.root / self.out / f"chunk-00003{suffix}", b"extra chunk")
        for field, invalid in [
            ("target_positions", 999), ("target_positions", 1000.0), ("target_positions", True),
            ("chunks", 0), ("chunks", -1), ("chunks", 4), ("chunks", 2.0),
            ("chunks", True), ("chunks", None), ("chunks", "2"),
            ("games", 12), ("games", 0), ("games", -1), ("games", 10.0), ("games", True),
        ]:
            with self.subTest(field=field, invalid=invalid):
                write_json(self.summary_path, {**self.saved_summary, field: invalid})
                with self.assertRaises(ValueError):
                    self.generation()

    def test_generation_requires_both_files_for_every_included_chunk(self):
        for chunk in range(2):
            for suffix in (".mnsd", ".json"):
                with self.subTest(chunk=chunk, suffix=suffix):
                    path = self.root / self.out / f"chunk-{chunk:05d}{suffix}"
                    contents = path.read_bytes()
                    path.unlink()
                    with self.assertRaises(ValueError):
                        self.generation()
                    write(path, contents)


class ResumeTests(RunnerCase):
    def assert_resumes_from_checkpoint_locations(self, runner, cycle, files, checkpoint, expected):
        nas = self.root / checkpoint
        remote = self.remote_root / checkpoint
        saved = b"saved checkpoint"
        self.assertEqual(self.remote.uploads, [])
        for location, nas_contents, remote_contents, uploads in (
            ("nas", saved, None, [checkpoint]),
            ("both", saved, saved, []),
            ("remote", None, saved, []),
        ):
            with self.subTest(location=location):
                for path, contents in ((nas, nas_contents), (remote, remote_contents)):
                    if contents is None:
                        path.unlink(missing_ok=True)
                    else:
                        write(path, contents)
                before = len(self.remote.uploads)
                self.assertEqual(runner.training_command(cycle, files, files), expected)
                self.assertEqual(self.remote.uploads[before:], uploads)
                self.assertEqual(remote.read_bytes(), saved)

    def test_training_uses_four_processes_and_floors_replay_threads_for_new_and_resumed_cycles(self):
        self.remote.hardware.update(gpu_count=4, cpus_available=18)
        options = replace(self.options, machine="vast", vast_instance=12345, session=None, colab_config=None, cycle_cu=None,
                          batch_size=1024)
        runner = Runner(options, self.remote)
        self.addCleanup(self.remote.trace.close)
        files = ["cycles/cycle-0001/selfplay/chunk-00000.mnsd"]
        prefix = ["uv", "run", "--frozen", "--project", "/workspace/src/tools/train/zero", "torchrun",
                  "--standalone", "--nproc-per-node", "4", "-m", "minase_zero", "train"]
        command = runner.training_command(1, files, files)
        self.assertEqual(command[:len(prefix)], prefix)
        self.assertEqual(command[command.index("--batch-size") + 1], "1024")
        self.assertEqual(command[command.index("--micro-batch-size") + 1], "256")
        self.assertEqual(command[command.index("--replay-threads") + 1], "4")
        self.assert_resumes_from_checkpoint_locations(
            runner, 1, files, "cycles/cycle-0001/train/checkpoint.pt",
            [*prefix, "--resume", "cycles/cycle-0001/train", "--device", "cuda", "--replay-threads", "4", "--lr", "0.01"],
        )

    def test_training_requires_one_cpu_per_gpu_before_upload_or_launch(self):
        self.remote.hardware.update(gpu_count=4, cpus_available=3)
        exists = self.remote.exists

        def unavailable(relative):
            if relative.endswith("/checkpoint.pt"):
                raise RuntimeError("remote checkpoint lookup unavailable")
            return exists(relative)

        with (patch.object(self.remote, "exists", side_effect=unavailable),
              self.assertRaisesRegex(ValueError, "CPU per GPU")):
            self.runner.training(1, ["unavailable.mnsd"], ["unavailable.mnsd"])
        self.assertEqual(self.remote.starts, [])
        self.assertEqual(self.remote.uploads, [])
        self.assertFalse((self.root / "cycles/cycle-0001/train-data.json").exists())

    def test_new_training_manifest_preserves_order_and_identical_bytes(self):
        files = ["old/a.mnsd", "new/局面 b.mnsd"]
        command = self.runner.training_command(1, files, files[-1:])
        path = self.root / "cycles/cycle-0001/train-data.json"
        self.assertEqual(json.loads(path.read_text(encoding="utf-8")), files)
        self.assertEqual(command[command.index("--data-list") + 1], "cycles/cycle-0001/train-data.json")
        self.assertNotIn("--data", command)
        os.utime(path, ns=(1_000_000_000, 1_000_000_000))
        before = path.read_bytes(), path.stat().st_mtime_ns
        self.runner.training_command(1, files, files[-1:])
        self.assertEqual((path.read_bytes(), path.stat().st_mtime_ns), before)
        self.assertFalse((self.root / "cycles/cycle-0001/train").exists())

    def test_different_training_manifest_stops_before_upload_or_launch(self):
        path = self.root / "cycles/cycle-0001/train-data.json"
        for before in (b'["different.mnsd"]\n', b'[ "expected.mnsd" ]\n'):
            with self.subTest(contents=before):
                write(path, before)
                with self.assertRaisesRegex(ValueError, "train-data.json"):
                    self.runner.training(1, ["expected.mnsd"], ["expected.mnsd"])
                self.assertEqual(path.read_bytes(), before)
                self.assertEqual(self.remote.starts, [])
                self.assertEqual(self.remote.uploads, [])

    def test_incomplete_generation_rejects_a_different_saved_commit_before_launch(self):
        out = "cycles/cycle-0001/selfplay"
        for location in (self.root, self.remote_root):
            with self.subTest(location=location):
                write_json(location / out / "config.json", {
                    "generation_commit": "c" * 40,
                    "network_sha256": digest(self.root / "cycles/cycle-0000/model.onnx"),
                    "start_position": "initial", "nn_backend": "tensorrt", "seed": 1000000000, "games": 10, "chunk_games": 5,
                    "simulations": 32, "resign_threshold": 0.0,
                })
                with self.assertRaises(ValueError):
                    self.runner.generation(1, out, "cycles/cycle-0000/model.onnx", 1000000000, 10, 5, 0.0, 1000)
                self.assertEqual(self.remote.starts, [])
                self.assertEqual(self.remote.uploads, [])
                self.assertFalse((self.root / out / "summary.json").exists())
                (self.root / out / "config.json").unlink()

    def test_remote_checkpoint_takes_precedence_over_nas_checkpoint(self):
        relative = "cycles/cycle-0001/train/checkpoint.pt"
        write(self.remote_root / relative, b"new checkpoint")
        write(self.root / relative, b"older checkpoint")
        files = ["cycles/cycle-0001/selfplay/chunk-00000.mnsd"]
        command = self.runner.training_command(1, files, files)
        self.assertEqual(command[command.index("train"):], ["train", "--resume", "cycles/cycle-0001/train", "--device", "cuda", "--replay-threads", "12", "--lr", "0.01"])
        self.assertEqual(self.remote.uploads, [])

    def test_nas_checkpoint_is_uploaded_for_resume(self):
        relative = "cycles/cycle-0001/train/checkpoint.pt"
        write(self.root / relative, b"saved checkpoint")
        files = ["cycles/cycle-0001/selfplay/chunk-00000.mnsd"]
        command = self.runner.training_command(1, files, files)
        self.assertEqual(command[command.index("train"):], ["train", "--resume", "cycles/cycle-0001/train", "--device", "cuda", "--replay-threads", "12", "--lr", "0.01"])
        self.assertEqual(self.remote.uploads, [relative])
        self.assertEqual((self.remote_root / relative).read_bytes(), b"saved checkpoint")

    def test_branch_training_uses_only_its_checkpoint_and_the_explicit_initial_cycle(self):
        options = replace(self.options, cycles_dir=Path("cycles-branch"), branch_from=2,
                          first_cycle=3, last_cycle=4, cycle1_reference_summary=None)
        runner = Runner(options, self.remote)
        self.addCleanup(self.remote.trace.close)
        write(self.remote_root / "cycles/cycle-0003/train/checkpoint.pt", b"mainline checkpoint")
        write(self.root / "cycles/cycle-0003/train/checkpoint.pt", b"mainline checkpoint")
        for cycle, initial in ((3, "cycles/cycle-0002/train/checkpoint.pt"),
                               (4, "cycles-branch/cycle-0003/train/checkpoint.pt")):
            files = [f"cycles-branch/cycle-{cycle:04d}/selfplay/chunk-00000.mnsd"]
            command = runner.training_command(cycle, files, files)
            self.assertEqual(command[command.index("--init") + 1], initial)
            self.assertEqual(command[command.index("--out-dir") + 1], f"cycles-branch/cycle-{cycle:04d}/train")
        self.assert_resumes_from_checkpoint_locations(
            runner, 3, ["cycles-branch/cycle-0003/selfplay/chunk-00000.mnsd"],
            "cycles-branch/cycle-0003/train/checkpoint.pt",
            ["uv", "run", "--frozen", "--project", "/content/src/tools/train/zero", "torchrun",
             "--standalone", "--nproc-per-node", "1", "-m", "minase_zero", "train",
             "--resume", "cycles-branch/cycle-0003/train", "--device", "cuda", "--replay-threads", "12", "--lr", "0.01"],
        )

    def test_new_training_passes_replay_buffer_and_every_explicit_setting(self):
        latest = ["cycles/cycle-0003/selfplay/chunk-00000.mnsd",
                  "cycles/cycle-0003/selfplay/chunk-00001.mnsd"]
        files = ["cycles/cycle-0002/selfplay/chunk-00000.mnsd", *latest]
        command = self.runner.training_command(3, files, latest)
        self.assertEqual(command, [
            "uv", "run", "--frozen", "--project", "/content/src/tools/train/zero",
            "torchrun", "--standalone", "--nproc-per-node", "1", "-m", "minase_zero", "train", "--init", "cycles/cycle-0002/train/checkpoint.pt",
            "--data-list", "cycles/cycle-0003/train-data.json", "--latest-data", *latest,
            "--out-dir", "cycles/cycle-0003/train", "--samples", "latest", "--cycle", "3", "--seed", "126",
            "--batch-size", "256", "--micro-batch-size", "256",
            "--lr", "0.01", "--lr-schedule", "constant",
            "--sample-multiplier", "1",
            "--momentum", "0.9", "--weight-decay", "0.0001", "--weight-decay-targets", "all",
            "--clip-grad-norm", "10", "--value-lambda", "0.333", "--precision", "bf16",
            "--checkpoint-steps", "200",
            "--device", "cuda", "--replay-threads", "12",
            "--trainer-commit", TRAINER_COMMIT,
        ])
        first_files = ["cycles/cycle-0001/selfplay/chunk-00000.mnsd"]
        first = self.runner.training_command(1, first_files, first_files)
        self.assertEqual(first[first.index("--init") + 1], "cycles/cycle-0000/checkpoint.pt")

    def test_completed_cycle_is_skipped_without_remote_jobs(self):
        append_cycle(self.root / "cycles.jsonl", {"cycle": 1})
        write(self.root / "nets/cycle-0001.onnx", b"published")
        self.runner.run()
        self.assertEqual(self.remote.machine_calls, 0)
        self.assertEqual(len(self.remote.balances), 4)
        self.assertEqual(self.remote.starts, [])
        self.assertFalse((self.root / "seed-ledger.jsonl").exists())

    def test_record_without_network_is_an_error(self):
        append_cycle(self.root / "cycles.jsonl", {"cycle": 1})
        with self.assertRaises(ValueError):
            self.runner.run()
        self.assertEqual(self.remote.starts, [])

    def test_duplicate_rows_are_rejected_before_remote_work(self):
        write(self.root / "cycles.jsonl", b'{"cycle":1}\n{"cycle":1}\n')
        write(self.root / "nets/cycle-0001.onnx", b"network")
        with self.assertRaises(ValueError):
            self.runner.run()
        self.assertEqual(self.remote.machine_calls, 0)

    def test_partial_final_registration_is_reported(self):
        append_cycle(self.root / "sessions.jsonl", {"cycle": 1})
        with self.assertRaises(ValueError):
            self.runner.run()
        self.assertEqual(self.remote.machine_calls, 0)

    def test_insufficient_deadline_or_balance_does_not_start_cycle(self):
        self.execute(replace(self.options, deadline=NOW + timedelta(minutes=39)))
        self.assertEqual(len(self.remote.balances), 4)
        self.remote.balances = [1.99]
        self.runner.run()
        self.assertEqual(self.remote.starts, [])
        self.assertEqual(self.remote.machine_calls, 0)
        self.assertFalse((self.root / "seed-ledger.jsonl").exists())


class RemoteTests(unittest.TestCase):
    def test_vast_helpers_load_from_the_repository_and_require_the_file(self):
        repository = Path(__file__).resolve().parents[4]
        self.assertEqual(Path(load_vast_common().__file__), repository / "scripts/vast/common/common.py")
        with tempfile.TemporaryDirectory() as directory:
            absent = Path(directory) / "tools/train/zero/minase_zero/runner.py"
            with patch.object(runner_module, "__file__", str(absent)), self.assertRaises(FileNotFoundError):
                load_vast_common()

    def test_vast_ssh_and_rsync_share_one_resolved_address_and_connection(self):
        common = load_vast_common()
        for host, rsync_host in (("192.0.2.10", "192.0.2.10"), ("2001:db8::10", "[2001:db8::10]")):
            with self.subTest(host=host), patch.object(common, "ssh_address", return_value=(host, 22222)) as address, \
                    patch("minase_zero.runner.load_vast_common", return_value=common), \
                    patch("minase_zero.runner.subprocess.run",
                          return_value=subprocess.CompletedProcess([], 0, "yes\n", "")) as run:
                remote = Remote(None)
                remote.connect("vast", 12345)
                self.assertTrue(remote.exists("model.onnx"))
                remote.upload(Path("/NAS"), ["checkpoint.pt", "data.mnsd"], 121)
                remote.download("model.onnx", Path("/tmp/model.onnx"), 420)
                self.assertTrue(remote.exists("checkpoint.pt"))
                address.assert_called_once_with(12345, 600)
                ssh = run.call_args_list[0].args[0]
                self.assertEqual(ssh[ssh.index("-i") + 1], str(Path.home() / ".ssh/id_vastai"))
                self.assertEqual(ssh[ssh.index("-p") + 1], "22222")
                self.assertEqual(ssh[-2], f"root@{host}")
                for option in ("BatchMode=yes", "StrictHostKeyChecking=accept-new", "ConnectTimeout=20",
                               "ServerAliveInterval=30", "ControlMaster=auto",
                               "ControlPath=/tmp/vast-cm-12345", "ControlPersist=900"):
                    self.assertIn(option, ssh)
                self.assertFalse(any("colab" in arg for arg in ssh))
                for call in run.call_args_list[1:3]:
                    argv = call.args[0]
                    self.assertEqual(argv[0], "rsync")
                    self.assertEqual(shlex.split(argv[argv.index("-e") + 1]), ssh[:-2])
                self.assertEqual(run.call_args_list[1].args[0][-1], f"root@{rsync_host}:/workspace/az/")
                self.assertEqual(run.call_args_list[2].args[0][-2], f"root@{rsync_host}:/workspace/az/model.onnx")

    def test_vast_retries_connections_without_resolving_the_address_again(self):
        common = load_vast_common()
        with (patch.object(common, "ssh_address", return_value=("192.0.2.10", 22222)) as address,
              patch.object(runner_module, "load_vast_common", return_value=common),
              patch.object(runner_module.time, "sleep"),
              patch.object(runner_module.subprocess, "run", side_effect=[
                  subprocess.CompletedProcess([], 255, "", "connection lost"),
                  subprocess.CompletedProcess([], 0, "yes\n", ""),
              ])):
            remote = Remote(None)
            remote.connect("vast", 12345)
            self.assertTrue(remote.exists("model.onnx"))
        address.assert_called_once_with(12345, 600)

    def test_detached_jobs_use_each_machines_work_source_and_cache(self):
        common = load_vast_common()
        for kind, base, session, instance in (("colab", "/content", "test", None),
                                               ("vast", "/workspace", None, 12345)):
            with self.subTest(kind=kind), tempfile.TemporaryDirectory() as directory, \
                    patch.object(common, "ssh_address", return_value=("192.0.2.10", 22222)), \
                    patch("minase_zero.runner.load_vast_common", return_value=common):
                root = Path(directory)
                (root / "work").mkdir()
                write(root / "env.sh", b"export TEST_ENV_LOADED=yes\n")
                remote = Remote(session, colab_config=root / "colab.json" if kind == "colab" else None)
                remote.connect(kind, instance)
                execute = local_ssh(root / "work", base + "/az",
                                    environment=(base + "/src/tools/train/zero", root / "env.sh"))
                with patch.object(runner_module.subprocess, "run", side_effect=execute):
                    self.assert_detached_job(
                        remote, root / "work", "job",
                        'printf "%s\\n" "$TEST_ENV_LOADED" "$XDG_CACHE_HOME" "$PYTHONPATH"',
                        expected_stdout=f"yes\n{base}/cache\n{base}/src/tools/train/zero\n",
                    )

    def test_large_missing_list_uses_stdin_below_linux_argument_limit(self):
        files = [f"cycles/{number:05d}/" + "局面" * 20 + ".mnsd" for number in range(2000)]
        self.assertGreater(len("".join(files).encode("utf-8")), 131072)

        def run(argv, **kwargs):
            self.assertTrue(all(len(arg.encode("utf-8")) < 131072 for arg in argv))
            self.assertEqual(json.loads(kwargs["input"]), files)
            return subprocess.CompletedProcess(argv, 0, json.dumps(files[::2]), "")

        with patch("minase_zero.runner.subprocess.run", side_effect=run):
            self.assertEqual(colab_remote("test").missing(files), files[::2])

    def test_large_sha256_list_uses_nul_stdin_below_linux_argument_limit(self):
        files = [f"cycles/{number:05d}/" + "局面" * 20 + " '\n.mnsd" for number in range(2000)]
        self.assertGreater(len("".join(files).encode("utf-8")), 131072)
        expected = {name: hashlib.sha256(name.encode("utf-8")).hexdigest() for name in files}

        def run(argv, **kwargs):
            self.assertTrue(all(len(arg.encode("utf-8")) < 131072 for arg in argv))
            self.assertEqual(kwargs["input"], "\0".join(files) + "\0")
            output = "".join(f"{checksum}  {name}\0" for name, checksum in expected.items())
            return subprocess.CompletedProcess(argv, 0, output, "")

        with patch("minase_zero.runner.subprocess.run", side_effect=run):
            self.assertEqual(colab_remote("test").sha256_many(files, 120), expected)

    def test_batch_transfer_uses_one_files_from_rsync_and_one_checksum_command(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory) / "NAS with spaces"
            destination = Path(directory) / "colab"
            destination.mkdir()
            files = ["old/chunk-00000.mnsd", "new/chunk-00001.mnsd", "new/chunk-00000.mnsd"]
            for name, size in zip(files, (1000000, 2000000, 500000)):
                write(root / name, b"x" * size)
            write(destination / files[0], (root / files[0]).read_bytes())
            remote = colab_remote("local")
            commands = []
            manifests = []
            original_run = subprocess.run

            def execute(argv, **kwargs):
                commands.append((argv, kwargs["timeout"]))
                if argv[0] == "rsync":
                    manifest = Path(argv[argv.index("--files-from") + 1])
                    manifests.append((manifest, manifest.read_bytes()))
                    self.assertIn("--from0", argv)
                    self.assertEqual(shlex.split(argv[argv.index("-e") + 1]), remote.ssh)
                    self.assertEqual(argv[-2:], [str(root) + "/", "root@colab:/content/az/"])
                    # 同じrsyncの引数で、転送先だけをローカルのディレクトリへ置き換える。
                    transport = argv.index("-e")
                    local = argv[:transport] + argv[transport + 2:-1] + [str(destination) + "/"]
                    return original_run(local, **kwargs)
                self.assertEqual(argv[0], "ssh")
                command = shlex.split(argv[-1])
                command[-1] = command[-1].replace("cd /content/az\n", "cd " + shlex.quote(str(destination)) + "\n")
                return original_run(command, **kwargs)

            with patch("minase_zero.runner.subprocess.run", side_effect=execute):
                send(remote, root, files)
            self.assertEqual(len(commands), 3)
            self.assertEqual(commands[0][1], 120)
            self.assertEqual(commands[1][0][0], "rsync")
            self.assertEqual(commands[1][1], 130.0)
            checksum_script = shlex.split(commands[2][0][-1])[-1].splitlines()[-1]
            self.assertEqual(shlex.split(checksum_script), ["xargs", "-0", "-r", "sha256sum", "--zero", "--"])
            self.assertEqual(commands[2][1], 130.0)
            self.assertEqual(len(manifests), 1)
            self.assertEqual(manifests[0][1], b"new/chunk-00001.mnsd\0new/chunk-00000.mnsd\0")
            self.assertFalse(manifests[0][0].exists())
            for name in files:
                self.assertEqual((destination / name).read_bytes(), (root / name).read_bytes())

    def test_batch_receive_uses_one_metadata_call_and_one_files_from_rsync(self):
        for received, missing, timeout in (
            (["old/chunk-00000.mnsd"], ["new/局面 '\n.mnsd", "new/summary.json"], 130.0),
            ([], ["cycles/cycle-0001/train/model.onnx"], 120.000068),
        ):
            with self.subTest(missing=missing), tempfile.TemporaryDirectory() as directory:
                root = Path(directory) / "NAS with spaces"
                source = Path(directory) / "colab"
                files = received + missing
                sizes = (1_000_000, 2_000_000, 500_000) if received else (17,)
                for name, size in zip(files, sizes, strict=True):
                    write(source / name, b"x" * size)
                for name in received:
                    write(root / name, (source / name).read_bytes())
                root.mkdir(exist_ok=True)
                remote = colab_remote("local")
                trace = root / "cycles-trace.jsonl"
                remote.trace = Trace(trace)
                calls, manifests = [], []
                original_run = subprocess.run
                ssh = local_ssh(source)

                def execute(argv, **kwargs):
                    calls.append((argv[0], kwargs["timeout"]))
                    if argv[0] == "ssh":
                        self.assertEqual(json.loads(kwargs["input"]), files)
                        return ssh(argv, **kwargs)
                    self.assertEqual(argv[0], "rsync")
                    self.assertIn("--from0", argv)
                    self.assertEqual(argv[-2], "root@colab:/content/az/")
                    staging = Path(argv[-1])
                    self.assertEqual(staging.parent, root)
                    self.assertTrue(staging.name.startswith(".receive-"))
                    manifest = Path(argv[argv.index("--files-from") + 1])
                    manifests.append(manifest)
                    self.assertEqual(manifest.read_bytes(), ("\0".join(missing) + "\0").encode())
                    transport = argv.index("-e")
                    self.assertEqual(shlex.split(argv[transport + 1]), remote.ssh)
                    local = argv[:transport] + argv[transport + 2:-2] + [str(source) + "/", argv[-1]]
                    return original_run(local, **kwargs)

                try:
                    with patch.object(runner_module.subprocess, "run", side_effect=execute):
                        self.assertEqual(receive_many(remote, root, files), len(missing))
                finally:
                    remote.trace.close()
                self.assertEqual([program for program, _ in calls], ["ssh", "rsync"])
                self.assertEqual(calls[0][1], 120)
                self.assertAlmostEqual(calls[1][1], timeout)
                self.assertEqual(len(manifests), 1)
                self.assertFalse(manifests[0].exists())
                self.assertEqual(list(root.glob(".receive-*")), [])
                for name in files:
                    self.assertEqual((root / name).read_bytes(), (source / name).read_bytes())
                spans = [row for row in map(json.loads, trace.read_text().splitlines()) if row["event"] == "span"]
                self.assertEqual([(row["kind"], row["label"], row["ok"]) for row in spans],
                                 [("receive", str(len(files)), True)])

    def test_send_reuses_verified_hashes_until_missing_or_reconnected(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory) / "NAS"
            destination = Path(directory) / "colab"
            checkpoint = "train/checkpoint.pt"
            restored, kept = "old/a.mnsd", "old/b.mnsd"
            files = [restored, kept, checkpoint]
            for name in files:
                write(root / name, name.encode())
            remote = colab_remote("local")

            def upload(source, names, timeout):
                for name in names:
                    write(destination / name, (source / name).read_bytes())

            with patch.object(remote, "missing",
                              side_effect=lambda names: [name for name in names if not (destination / name).is_file()]) as missing, \
                    patch.object(remote, "upload", side_effect=upload) as transfer, \
                    patch.object(remote, "sha256_many",
                                 side_effect=lambda names, _: {name: digest(destination / name) for name in names}) as remote_hash, \
                    patch.object(runner_module, "sha256", wraps=runner_module.sha256) as local_hash:
                send(remote, root, files)
                send(remote, root, files)
                (destination / restored).unlink()
                send(remote, root, files)
                remote.connect("colab", None)
                send(remote, root, files)
            checks = [files, [checkpoint], [restored, checkpoint], files]
            self.assertEqual([call.args for call in missing.call_args_list], [(files,)] * 4)
            self.assertEqual([call.args[1] for call in transfer.call_args_list], [files, [restored]])
            self.assertEqual([call.args[0] for call in remote_hash.call_args_list], checks)
            self.assertEqual([call.args[0] for call in local_hash.call_args_list],
                             [root / name for names in checks for name in names])

    def test_batch_checksum_rejects_missing_duplicate_or_malformed_results(self):
        remote = colab_remote("local")
        first = "a" * 64 + "  first.mnsd\0"
        second = "b" * 64 + "  second.mnsd\0"
        for output in (first, first + first, first + second[:-1], first + "invalid\0",
                       first + second + "c" * 64 + "  unexpected.mnsd\0"):
            with self.subTest(output=output), patch.object(remote, "shell", return_value=output):
                with self.assertRaises(ValueError):
                    remote.sha256_many(["first.mnsd", "second.mnsd"], 120)

    def test_batch_file_digests_reject_missing_duplicate_or_malformed_records(self):
        remote = colab_remote("local")
        first = ["first.mnsd", "a" * 64, 13]
        second = ["second.json", "b" * 64, 0]
        records = ([first], [first, first, second], [first, second, ["extra", "c" * 64, 1]],
                   [first, ["second.json", "bad hash", 0]], [first, ["second.json", "b" * 64, -1]],
                   [first, ["second.json", "b" * 64, True]], [first, ["second.json", "b" * 64, "0"]],
                   [first, ["second.json", "b" * 64]], {"first.mnsd": "a" * 64})
        for output in ["not JSON", *(json.dumps(rows) for rows in records)]:
            with self.subTest(output=output), patch.object(remote, "shell", return_value=output), \
                    self.assertRaises(ValueError):
                remote.digests(["first.mnsd", "second.json"], 120)

    def test_batch_receive_fails_before_transfer_when_a_remote_file_is_absent(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory) / "NAS"
            source = Path(directory) / "colab"
            root.mkdir()
            write(source / "chunk-00000.mnsd", b"teacher data")
            remote = colab_remote("local")
            with patch.object(remote, "shell", side_effect=lambda *args: local_shell(source, *args)), \
                    patch.object(remote, "download_many") as transfer, \
                    self.assertRaisesRegex(RuntimeError, "summary.json"):
                receive_many(remote, root, ["chunk-00000.mnsd", "summary.json"])
            transfer.assert_not_called()
            self.assertEqual(list(root.iterdir()), [])

    def test_failed_batch_transfer_removes_its_file_list(self):
        remote = colab_remote("local")
        manifests = []

        def fail(argv, **kwargs):
            manifests.append(Path(argv[argv.index("--files-from") + 1]))
            self.assertTrue(manifests[0].is_file())
            return subprocess.CompletedProcess(argv, 23, "", "transfer failed")

        with patch("minase_zero.runner.subprocess.run", side_effect=fail), self.assertRaises(RuntimeError):
            remote.upload(Path("/NAS"), ["file.mnsd"], 121)
        self.assertFalse(manifests[0].exists())

    def test_remote_size_reads_decimal_bytes_for_quoted_paths(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            remote = colab_remote("local")
            relative = "-train output/checkpoint 'one'.pt"
            with patch.object(runner_module.subprocess, "run", side_effect=local_ssh(root)):
                write(root / relative, b"")
                for size in (0, 300_000_000):
                    with self.subTest(size=size), (root / relative).open("r+b") as file:
                        file.truncate(size)
                        self.assertEqual(remote.size(relative), size)

    def test_remote_size_rejects_invalid_responses(self):
        remote = colab_remote("local")
        for output in ("", "\n", "-1\n", "+1\n", "1.5\n", "1_000\n", "0x10\n", "１２\n",
                       "not-an-integer\n", "12 bytes\n", "12\n34\n"):
            with self.subTest(output=output), patch.object(remote, "shell", return_value=output), \
                    self.assertRaises(ValueError):
                remote.size("checkpoint.pt")

    def test_remote_copy_is_independent_of_original_and_can_be_removed(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            original = "train output/checkpoint.pt"
            snapshot = "train output/.checkpoint.pt.snapshot"
            write(root / original, b"before replacement")
            remote = colab_remote("local")

            def shell(script, timeout):
                return subprocess.run(["bash", "-c", script], cwd=root, capture_output=True,
                                      text=True, check=True, timeout=timeout).stdout

            with patch.object(remote, "shell", side_effect=shell):
                remote.copy(original, snapshot)
                replacement = root / "train output/checkpoint.pt.tmp"
                write(replacement, b"after replacement")
                replacement.replace(root / original)
                self.assertEqual((root / snapshot).read_bytes(), b"before replacement")
                remote.remove(snapshot)
            self.assertFalse((root / snapshot).exists())
            self.assertEqual((root / original).read_bytes(), b"after replacement")

    def test_missing_remote_working_directory_stops_before_commands(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            remote = colab_remote("local")

            execute = local_ssh(root / "absent")
            with (patch.object(runner_module.subprocess, "run", side_effect=execute),
                  self.assertRaisesRegex(RuntimeError, "absent")):
                remote.shell("echo first\nprintf wrong > marker", 120)
            self.assertFalse((root / "marker").exists())

    def test_ssh_and_rsync_share_control_connection_and_use_timeout(self):
        remote = colab_remote("l4-one")
        with patch("minase_zero.runner.subprocess.run", return_value=subprocess.CompletedProcess([], 0, "yes\n", "")) as run:
            self.assertTrue(remote.exists("cycles/cycle-0001/train/checkpoint.pt"))
            remote.download("cycles/cycle-0001/train/checkpoint.pt", Path("/tmp/local-checkpoint"), 121.25)
        ssh_call, rsync_call = run.call_args_list
        ssh = ssh_call.args[0]
        self.assertIn("ProxyCommand=colab --config /tmp/colab-cfg-l4-one.json ssh --proxy-mode", ssh)
        self.assertFalse(any(" -s " in arg for arg in ssh))
        self.assertIn("ControlMaster=auto", ssh)
        expected_ctrl = runner_module.load_colab_ops().control_socket_path("l4-one")
        self.assertIn(f"ControlPath={expected_ctrl}", ssh)
        self.assertIn("ControlPersist=900", ssh)
        rsync = rsync_call.args[0]
        self.assertEqual(shlex.split(rsync[rsync.index("-e") + 1]), ssh[:ssh.index("root@colab")])
        self.assertEqual(ssh_call.kwargs["timeout"], 120)
        self.assertEqual(rsync_call.kwargs["timeout"], 121.25)

    def test_transient_connections_are_retried_at_most_five_times(self):
        fake_ops = SimpleNamespace(
            control_socket_path=lambda name: Path(f"/tmp/colab-cm-{name}"),
            build_ssh_options=lambda cfg, ctrl: [
                "ssh", "-o", f"ProxyCommand=colab --config {cfg} ssh --proxy-mode",
                "-o", "ControlMaster=auto", "-o", f"ControlPath={ctrl}", "-o", "ControlPersist=900",
            ],
            query_status_command=lambda: ["/usr/bin/colab-python", "colab_query.py", "status"],
            parse_balance_from_status=lambda out: json.loads(out)["consumption"]["balance_cu"],
        )
        for code, error in ((255, "connection lost"), (1, "HTTP 429 Too Many Requests"),
                            (12, "rsync: connection unexpectedly closed (code 255)")):
            with self.subTest(code=code), patch("minase_zero.runner.time.sleep") as sleep, \
                    patch("minase_zero.runner.load_colab_ops", return_value=fake_ops):
                remote = colab_remote("l4-one")
                with patch("minase_zero.runner.subprocess.run", return_value=subprocess.CompletedProcess([], code, "", error)) as run:
                    with self.assertRaises(RuntimeError):
                        if code == 12:
                            remote.download("model.onnx", Path("/tmp/unused"), 420)
                        else:
                            remote.usage()
                self.assertEqual(run.call_count, 6)
                self.assertEqual([call.args for call in sleep.call_args_list], [(30,)] * 5)

    def test_remote_call_trace_records_each_retry_and_appends(self):
        fake_ops = SimpleNamespace(
            control_socket_path=lambda name: Path(f"/tmp/colab-cm-{name}"),
            build_ssh_options=lambda cfg, ctrl: [
                "ssh", "-o", f"ProxyCommand=colab --config {cfg} ssh --proxy-mode",
                "-o", "ControlMaster=auto", "-o", f"ControlPath={ctrl}", "-o", "ControlPersist=900",
            ],
            query_status_command=lambda: ["/usr/bin/colab-python", "colab_query.py", "status"],
            parse_balance_from_status=lambda out: json.loads(out)["consumption"]["balance_cu"],
        )
        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory) / "cycles-trace.jsonl"
            previous = '{"event":"call","cycle":1,"program":"colab","started":10,"ended":11,"returncode":0}\n'
            path.write_text(previous)
            with patch("minase_zero.runner.load_colab_ops", return_value=fake_ops):
                remote = colab_remote("local")
                remote.trace = Trace(path)
                remote.trace.cycle = 2
                lost = subprocess.CompletedProcess([], 255, "", "connection lost")
                limited = subprocess.CompletedProcess([], 1, "", "HTTP 429 Too Many Requests")
                payload = json.dumps({"account_email": "u@example.com", "consumption": {"balance_cu": 12.5, "rate_cu_per_hour": 0.0, "assignments_count": 0}, "assignments": []})
                recovered = subprocess.CompletedProcess([], 0, payload + "\n", "")
                attempts = iter(((2, lost), (2, limited), (3, recovered), (1, lost), (1, recovered)))
                now = 100

                def advance(seconds):
                    nonlocal now
                    now += seconds

                def run(*args, **kwargs):
                    duration, result = next(attempts)
                    advance(duration)
                    return result

                try:
                    with (patch.object(runner_module.time, "sleep", side_effect=advance),
                          patch.object(runner_module.time, "time", side_effect=lambda: now),
                          patch.object(runner_module.subprocess, "run", side_effect=run)):
                        self.assertEqual(remote.usage(), 12.5)
                        self.assertEqual(colab_remote("l4-one").usage(), 12.5)
                    contents = path.read_text()
                finally:
                    remote.trace.close()
            self.assertTrue(contents.startswith(previous))
            rows = [json.loads(line) for line in contents[len(previous):].splitlines()]
            self.assertEqual([(row["event"], row["cycle"], row["program"], row["returncode"]) for row in rows],
                             [("call", 2, "/usr/bin/colab-python", code) for code in (255, 1, 0)])
            self.assertEqual([(row["started"], row["ended"]) for row in rows],
                             [(100, 102), (132, 134), (164, 167)])

    def test_timed_out_call_trace_records_null_returncode(self):
        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory) / "cycles-trace.jsonl"
            remote = colab_remote("local")
            remote.trace = Trace(path)
            self.assertFalse(path.exists())
            now = 10

            def time_out(argv, *, timeout, **kwargs):
                nonlocal now
                now += timeout
                raise subprocess.TimeoutExpired(argv, timeout)

            try:
                with (patch.object(runner_module.time, "time", side_effect=lambda: now),
                      patch.object(runner_module.subprocess, "run", side_effect=time_out),
                      self.assertRaisesRegex(RuntimeError, "timed out")):
                    remote.shell("true", 120)
                row = json.loads(path.read_text())
            finally:
                remote.trace.close()
            self.assertEqual((row["event"], row["cycle"], row["program"], row["returncode"]),
                             ("call", None, "ssh", None))
            self.assertEqual((row["started"], row["ended"]), (10, 130))

    def test_remote_clock_rejects_malformed_output(self):
        remote = colab_remote("local")
        for output in ("", "1700000000\n", "1700000000.12345678\n", " 1700000000.123456789\n",
                       "1700000000.123456789\n\n"):
            with self.subTest(output=output), patch.object(remote, "shell", return_value=output), \
                    self.assertRaises(ValueError):
                remote.clock("job")

    def test_command_failure_and_timeout_are_not_retried(self):
        fake_ops = SimpleNamespace(
            control_socket_path=lambda name: Path(f"/tmp/colab-cm-{name}"),
            build_ssh_options=lambda cfg, ctrl: [
                "ssh", "-o", f"ProxyCommand=colab --config {cfg} ssh --proxy-mode",
                "-o", "ControlMaster=auto", "-o", f"ControlPath={ctrl}", "-o", "ControlPersist=900",
            ],
            query_status_command=lambda: ["/usr/bin/colab-python", "colab_query.py", "status"],
            parse_balance_from_status=lambda out: json.loads(out)["consumption"]["balance_cu"],
        )
        with patch("minase_zero.runner.time.sleep") as sleep, \
                patch("minase_zero.runner.load_colab_ops", return_value=fake_ops):
            with patch("minase_zero.runner.subprocess.run", return_value=subprocess.CompletedProcess([], 2, "", "invalid command")) as run:
                with self.assertRaises(RuntimeError):
                    colab_remote("l4-one").usage()
                self.assertEqual(run.call_count, 1)
            with patch("minase_zero.runner.subprocess.run", side_effect=subprocess.TimeoutExpired("ssh", 120)) as run:
                with self.assertRaises(RuntimeError):
                    colab_remote("l4-one").exists("file")
                self.assertEqual(run.call_count, 1)
            sleep.assert_not_called()

    def test_rsync_retries_timeout_and_stream_disconnects_up_to_limit(self):
        with tempfile.TemporaryDirectory() as directory:
            trace_path = Path(directory) / "rsync-trace.jsonl"
            remote = colab_remote("local")
            remote.trace = Trace(trace_path)
            self.addCleanup(remote.trace.close)
            outcomes = [
                subprocess.TimeoutExpired(["rsync"], 320),
                subprocess.CompletedProcess(["rsync"], 12, "", "rsync error: error in rsync protocol data stream (code 12)"),
                subprocess.CompletedProcess(["rsync"], 30, "", "rsync error: timeout in data send/receive (code 30)"),
                subprocess.CompletedProcess(["rsync"], 35, "", "rsync error: timeout waiting for daemon connection (code 35)"),
                subprocess.CompletedProcess(["rsync"], 0, "", ""),
            ]
            with (
                patch("minase_zero.runner.time.sleep") as sleep,
                patch("minase_zero.runner.subprocess.run", side_effect=outcomes) as run,
            ):
                remote.download("train/checkpoint.pt", Path(directory) / "out.pt", 320)
            self.assertEqual(run.call_count, 5)
            self.assertEqual(sleep.call_args_list, [unittest.mock.call(30)] * 4)
            rows = [json.loads(line) for line in trace_path.read_text(encoding="utf-8").splitlines()]
            self.assertEqual(
                [(row["program"], row["returncode"]) for row in rows],
                [("rsync", None), ("rsync", 12), ("rsync", 30), ("rsync", 35), ("rsync", 0)],
            )

            # Six consecutive rsync timeouts exhaust the 5 retries and raise RuntimeError.
            before_retries = []
            with (
                patch.object(remote, "_before_retry", side_effect=lambda argv: before_retries.append(argv[0])),
                patch("minase_zero.runner.time.sleep") as sleep_fail,
                patch("minase_zero.runner.subprocess.run", side_effect=subprocess.TimeoutExpired(["rsync"], 320)) as run_fail,
                self.assertRaisesRegex(RuntimeError, "rsync timed out"),
            ):
                remote.download("train/checkpoint.pt", Path(directory) / "out2.pt", 320)
            self.assertEqual(run_fail.call_count, 6)
            self.assertEqual(before_retries, ["rsync"] * 5)
            self.assertEqual(sleep_fail.call_args_list, [unittest.mock.call(30)] * 5)

    def test_cycle_worker_budgeted_remote_charges_real_remote_rsync_retries(self):
        repo_root = Path(__file__).resolve().parents[4]
        sys.path.insert(0, str(repo_root))
        self.addCleanup(lambda: sys.path.remove(str(repo_root)) if str(repo_root) in sys.path else None)
        from scripts.vast.zero import cycle_worker, rental, zero_vast

        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            minase_stub = root / "minase"
            write(minase_stub, b"stub")

            def run_case(file_size: int, outcomes: list):
                journal_path = root / f"transfers-{file_size}.json"
                rental.TransferJournal(
                    journal_path, zero_vast.TransferTracker(upload_bytes_cap=100, download_bytes_cap=500)
                ).save()

                def fake_connect(self_remote, kind, vast_instance):
                    self_remote.kind = kind
                    self_remote.vast_instance = vast_instance
                    self_remote.paths = runner_module.RemotePaths("vast")
                    self_remote.verified = {}
                    self_remote.host = "127.0.0.1"
                    self_remote.ssh = ["ssh"]
                    self_remote.rsync_root = "root@127.0.0.1:/workspace/az/"

                def fake_runner_run(self_runner):
                    self_runner.remote.download("b/cycle-0106/train/.checkpoint.pt.snapshot", root / "ckpt.pt", 320)

                argv = [
                    "cycle_worker", "--transfer-journal", str(journal_path),
                    "--root", str(root), "--minase", str(minase_stub), "--cycles-dir", "b",
                    "--base-cycles-dir", "base", "--machine", "vast", "--vast-instance", "123",
                    "--generation-commit", "a" * 40, "--trainer-commit", "a" * 40,
                    "--deadline", "2026-12-30T00:00:00+00:00", "--branch-from", "100",
                    "--first-cycle", "106", "--last-cycle", "106",
                    "--generation-seed-offset", "5000000", "--train-seed-base", "2000000",
                    "--cycle-minutes", "54", "--target-positions", "100000", "--chunks", "20",
                    "--simulations", "32", "--threads-per-gpu", "8", "--games-per-thread", "8",
                    "--replay-buffer-games", "2000", "--batch-size", "1024", "--checkpoint-steps", "500",
                    "--micro-batch-size", "256", "--sample-multiplier", "2", "--nn-cp-per-logit", "1072.65",
                    "--lr", "0.02", "--momentum", "0.9", "--weight-decay", "0.0001",
                    "--clip-grad-norm", "1.0", "--value-lambda", "1.0", "--poll-seconds", "60",
                    "--start-position", "shuffled-setup", "--lr-schedule", "constant",
                    "--weight-decay-targets", "all", "--precision", "bf16",
                ]
                with (
                    patch.object(sys, "argv", argv),
                    patch.object(Remote, "connect", fake_connect),
                    patch.object(Remote, "size", return_value=file_size),
                    patch.object(runner_module.Runner, "run", fake_runner_run),
                    patch("minase_zero.runner.subprocess.run", side_effect=outcomes) as run_mock,
                    patch("minase_zero.runner.time.sleep") as sleep_mock,
                ):
                    rc = cycle_worker.main()
                loaded = rental.TransferJournal.load(journal_path)
                return rc, run_mock.call_count, sleep_mock.call_args_list, loaded.tracker.downloaded

            rc_ok, calls_ok, sleeps_ok, dl_ok = run_case(
                150,
                [
                    subprocess.TimeoutExpired(["rsync"], 320),
                    subprocess.CompletedProcess(["rsync"], 12, "", "code 12"),
                    subprocess.CompletedProcess(["rsync"], 0, "", ""),
                ],
            )
            self.assertEqual(rc_ok, 0)
            self.assertEqual(calls_ok, 3)
            self.assertEqual(sleeps_ok, [unittest.mock.call(30), unittest.mock.call(30)])
            self.assertEqual(dl_ok, 450)

            rc_cap, calls_cap, sleeps_cap, dl_cap = run_case(
                300,
                [
                    subprocess.TimeoutExpired(["rsync"], 320),
                    subprocess.CompletedProcess(["rsync"], 0, "", ""),
                ],
            )
            self.assertEqual(rc_cap, 75)
            self.assertEqual(calls_cap, 1)
            self.assertEqual(sleeps_cap, [])
            self.assertEqual(dl_cap, 300)

    def test_remote_status_detects_live_dead_and_completed_processes(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            remote = colab_remote("local")

            def shell(script, timeout):
                result = subprocess.run(["bash", "-c", script], cwd=root, capture_output=True, text=True, timeout=timeout)
                if result.returncode:
                    raise RuntimeError(result.stderr)
                return result.stdout

            with patch.object(remote, "shell", side_effect=shell):
                for stem in ("job", "experiments/branch's run/cycle-0001/train"):
                    with self.subTest(stem=stem):
                        self.assertEqual(remote.status(stem), "new")
                        write(root / (stem + ".pid"), str(os.getpid()).encode())
                        self.assertEqual(remote.status(stem), "running")
                        write(root / (stem + ".pid"), b"2147483647")
                        with self.assertRaisesRegex(RuntimeError, "process disappeared without an exit code"):
                            remote.status(stem)
                        write(root / (stem + ".exit"), b"7\n")
                        self.assertEqual(remote.status(stem), 7)

    def test_wait_returns_early_for_new_chunk_json_with_sorted_regular_files(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            stem = "branch's run/selfplay"
            remote = colab_remote("local")
            known = frozenset({"chunk-00000.json"})
            write(root / (stem + ".pid"), str(os.getpid()).encode())
            write(root / stem / "chunk-00000.json", b"{}\n")
            write(root / stem / "config.json", b"{}\n")
            (root / stem / "chunk-99999.json").mkdir()
            sleeps = []

            def commit():
                write(root / stem / "chunk-00001.mnsd", b"new data")
                write(root / stem / "chunk-00001.json", b"{}\n")

            def shell(command, timeout, input_text):
                self.assertEqual(timeout, 122.5)
                return run_remote_poll(root, command, timeout, input_text, sleeps=sleeps, after_sleep=commit)

            with patch.object(remote, "shell", side_effect=shell):
                result = remote.wait(stem, stem, known, 2.5)
            self.assertEqual(result, ("running", [
                "chunk-00000.json", "chunk-00001.json", "chunk-00001.mnsd", "config.json",
            ]))
            self.assertEqual(sleeps, [1])

    def test_wait_returns_exit_code_within_one_poll_after_process_ends(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            remote = colab_remote("local")
            write(root / "job.pid", str(os.getpid()).encode())
            sleeps = []

            def shell(command, timeout, input_text):
                return run_remote_poll(root, command, timeout, input_text, sleeps=sleeps,
                                       after_sleep=lambda: write(root / "job.exit", b"7\n"))

            with patch.object(remote, "shell", side_effect=shell):
                self.assertEqual(remote.wait("job", None, frozenset(), 2.5), (7, []))
            self.assertEqual(sleeps, [1])
            path = root / "trace.jsonl"
            remote.trace = Trace(path)
            self.addCleanup(remote.trace.close)
            with patch.object(remote, "shell", side_effect=lambda *args: local_shell(root, *args)):
                self.assertEqual(remote.wait("job", None, frozenset(), 2.5), (7, []))
            row = json.loads(path.read_text())
            self.assertEqual((row["event"], row["kind"], row["label"], row["result"]),
                             ("span", "status", "job", 7))

    def test_wait_returns_running_when_no_change_occurs_before_deadline(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            remote = colab_remote("local")
            write(root / "job.pid", str(os.getpid()).encode())
            write(root / "job/chunk-00000.json", b"{}\n")
            write(root / "job/chunk-00001.mnsd", b"not committed yet")
            sleeps = []

            with patch.object(remote, "shell", side_effect=lambda *args: run_remote_poll(
                root, *args, sleeps=sleeps, after_sleep=lambda: None,
            )):
                result = remote.wait("job", "job", frozenset({"chunk-00000.json"}), 0.25)
            self.assertEqual(result, ("running", ["chunk-00000.json", "chunk-00001.mnsd"]))
            self.assertEqual(sleeps, [0.25])

    def test_wait_stops_if_process_disappeared_without_an_exit_code(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            remote = colab_remote("local")
            write(root / "job.pid", b"2147483647\n")
            with patch.object(remote, "shell", side_effect=lambda *args: local_shell(root, *args)), \
                    self.assertRaisesRegex(RuntimeError, "process disappeared without an exit code"):
                remote.wait("job", None, frozenset(), 0.2)

    def assert_detached_job(self, remote, root, stem, body, *, code=0, expected_stdout="output\n"):
        # A job that waits for release cannot finish before the SSH launcher returns.
        release = root / (stem + ".release")
        ready = root / (stem + ".ready")
        pid_file = root / (stem + ".pid")
        end = root / (stem + ".exit")
        out, err = stem + ".out", stem + ".err"
        started, ended = root / (stem + ".clock-start"), root / (stem + ".clock-end")
        job = (
            "if read -r input; then echo unexpected-input; exit 99; fi\n"
            + body + "\necho problem >&2\n"
            + f"test -s {shlex.quote(str(started))}\n"
            + f"test ! -e {shlex.quote(str(ended))}\n"
            + f": > {shlex.quote(str(ready))}\n"
            + f"until test -f {shlex.quote(str(release))}; do sleep 0.01; done\nexit {code}"
        )
        try:
            remote.start(stem, job, out, err)
            wait_for_file(ready)
            pid = int(pid_file.read_text())
            self.assertEqual(os.getsid(pid), pid)
            self.assertEqual(remote.status(stem), "running")
            self.assertFalse(end.exists())
        finally:
            if ready.exists() or pid_file.exists():
                release.touch()
                if pid_file.exists():
                    pid = int(pid_file.read_text())
                    try:
                        descriptor = os.pidfd_open(pid)
                    except ProcessLookupError:
                        pass
                    else:
                        try:
                            readable, _, _ = select.select([descriptor], [], [], 10)
                            if not readable:
                                if os.getpgid(pid) == pid:
                                    os.killpg(pid, 9)
                                else:
                                    os.kill(pid, 9)
                                self.fail(f"detached job did not exit: {pid}")
                        finally:
                            os.close(descriptor)
        self.assertEqual(end.read_text(), f"{code}\n")
        self.assertEqual(remote.status(stem), code)
        before = {name: (root / name).read_bytes() for name in (out, err)}
        self.assertEqual(before, {out: expected_stdout.encode(), err: b"problem\n"})
        remote.start(stem, "echo must-not-run", out, err)
        self.assertEqual(pid_file.read_text().strip(), str(pid))
        self.assertEqual({name: (root / name).read_bytes() for name in (out, err)}, before)

    def test_detached_job_records_clock_at_start_and_end_for_success_and_failure(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            write(root / "env.sh", b"# test environment\n")
            date = root / "bin/date"
            write(date, b"""#!/bin/sh
test "$1" = +%s.%N || exit 1
if test -e "$CLOCK_TICK"; then
    printf '1700000007.987654321\\n'
else
    : > "$CLOCK_TICK"
    printf '1700000000.123456789\\n'
fi
""")
            date.chmod(0o755)
            path = root / "cycles-trace.jsonl"
            remote = colab_remote("local")
            trace = Trace(path)

            try:
                for stem, code, traced in (("job", 7, False), ("branch's runs/job-0", 0, True),
                                           ("branch's runs/job-7", 7, True)):
                    with self.subTest(stem=stem, code=code, traced=traced):
                        remote.trace = trace if traced else None
                        env = {**os.environ, "PATH": f"{date.parent}{os.pathsep}{os.environ['PATH']}",
                               "CLOCK_TICK": str(root / (stem + ".tick"))}
                        execute = local_ssh(root, environment=("/content/src/tools/train/zero", root / "env.sh"), env=env)
                        with patch.object(runner_module.subprocess, "run", side_effect=execute):
                            self.assert_detached_job(remote, root, stem, "echo output", code=code)
                        self.assertEqual((root / (stem + ".clock-start")).read_text(), "1700000000.123456789\n")
                        self.assertEqual((root / (stem + ".clock-end")).read_text(), "1700000007.987654321\n")
                rows = [json.loads(line) for line in path.read_text().splitlines()]
            finally:
                trace.close()
            spans = [row for row in rows if row["event"] == "span"]
            self.assertEqual([(row["kind"], row["label"], row["ok"]) for row in spans], [
                (kind, f"branch's runs/job-{code}", True)
                for code in (0, 7) for kind in ("start", "status", "status", "start")
            ])
            self.assertEqual([row["result"] for row in spans if row["kind"] == "status"], ["running", 0, "running", 7])


class MachineTests(unittest.TestCase):
    """GPUの同一性とcgroupの境界値はphase3a.mdの照会規則から定める。"""

    def setUp(self):
        temporary = tempfile.TemporaryDirectory(prefix="minase-machine-")
        self.addCleanup(temporary.cleanup)
        self.cgroup = Path(temporary.name)
        self.gpus = "NVIDIA RTX 4090, 24564\n"
        self.cpuset = 8
        self.cpuinfo = "processor : 0\nmodel name : Test CPU\n"
        self.nproc = 32
        read_text = Path.read_text

        def read(path, *args, **kwargs):
            if path == Path("/proc/cpuinfo"):
                return self.cpuinfo
            return read_text(path, *args, **kwargs)

        def output(argv, **kwargs):
            self.assertTrue(kwargs["text"])
            if argv == ["nproc"]:
                return f"{self.nproc}\n"
            self.assertEqual(argv, ["nvidia-smi", "--query-gpu=name,memory.total", "--format=csv,noheader,nounits"])
            return self.gpus

        for target, replacement in (("pathlib.Path.read_text", read),
                                     ("subprocess.check_output", output),
                                     ("os.sched_getaffinity", lambda pid: set(range(self.cpuset)))):
            mock = patch(target, replacement)
            mock.start()
            self.addCleanup(mock.stop)

    def test_gpu_count_accepts_one_or_four_identical_rows(self):
        write(self.cgroup / "cpu.max", b"max 100000\n")
        for count in (1, 4):
            with self.subTest(count=count):
                self.gpus = "NVIDIA RTX 4090, 24564\n" * count
                self.assertEqual(machine_info(str(self.cgroup)), {
                    "gpu": "NVIDIA RTX 4090", "gpu_memory_mib": 24564, "gpu_count": count,
                    "cpu": "Test CPU", "nproc": 32, "cpus_available": 8,
                })

    def test_gpu_query_rejects_empty_mixed_and_incomplete_rows(self):
        write(self.cgroup / "cpu.max", b"max 100000\n")
        for output in ("", " \n", "NVIDIA RTX 4090, 24564\nNVIDIA RTX 4080, 24564\n",
                       "NVIDIA RTX 4090, 24564\nNVIDIA RTX 4090, 24563\n",
                       "NVIDIA RTX 4090\n", "NVIDIA RTX 4090, N/A\n", ", 24564\n",
                       "NVIDIA RTX 4090, 0\n"):
            with self.subTest(output=output), self.assertRaises(ValueError):
                self.gpus = output
                machine_info(str(self.cgroup))

    def test_cgroup_v2_uses_the_smaller_of_cpuset_and_floored_quota(self):
        for allocation, cpuset, expected in (("max 100000", 8, 8), ("400000 100000", 8, 4),
                                             ("350000 100000", 8, 3), ("400000 100000", 2, 2),
                                             ("50000 100000", 8, 0)):
            with self.subTest(allocation=allocation, cpuset=cpuset):
                write(self.cgroup / "cpu.max", allocation.encode())
                self.cpuset = cpuset
                self.assertEqual(machine_info(str(self.cgroup))["cpus_available"], expected)

    def test_machine_query_requires_cpu_name_nproc_and_affinity(self):
        write(self.cgroup / "cpu.max", b"max 100000\n")
        for cpuinfo, nproc, cpuset in (("", 32, 8), ("model name : \n", 32, 8),
                                       ("model name : Test CPU\n", 0, 8),
                                       ("model name : Test CPU\n", "N/A", 8),
                                       ("model name : Test CPU\n", 32, 0)):
            with self.subTest(cpuinfo=cpuinfo, nproc=nproc, cpuset=cpuset), self.assertRaises(ValueError):
                self.cpuinfo, self.nproc, self.cpuset = cpuinfo, nproc, cpuset
                machine_info(str(self.cgroup))

    def test_cgroup_v1_uses_unlimited_or_floored_quota(self):
        write(self.cgroup / "cpu/cpu.cfs_period_us", b"100000\n")
        for quota, cpuset, expected in ((-1, 8, 8), (400000, 8, 4), (350000, 8, 3), (400000, 2, 2)):
            with self.subTest(quota=quota, cpuset=cpuset):
                write(self.cgroup / "cpu/cpu.cfs_quota_us", str(quota).encode())
                self.cpuset = cpuset
                self.assertEqual(machine_info(str(self.cgroup))["cpus_available"], expected)

    def test_cgroup_missing_or_invalid_allocation_is_an_error(self):
        with self.assertRaises(ValueError):
            machine_info(str(self.cgroup))
        for allocation in ("", "max", "max 0", "max -1", "0 100000", "-1 100000", "invalid 100000"):
            with self.subTest(allocation=allocation), self.assertRaises(ValueError):
                write(self.cgroup / "cpu.max", allocation.encode())
                machine_info(str(self.cgroup))
        (self.cgroup / "cpu.max").unlink()
        write(self.cgroup / "cpu/cpu.cfs_quota_us", b"-1\n")
        with self.assertRaises(FileNotFoundError):
            machine_info(str(self.cgroup))
        for quota, period in ((-1, 0), (0, 100000), (-2, 100000)):
            with self.subTest(quota=quota, period=period), self.assertRaises(ValueError):
                write(self.cgroup / "cpu/cpu.cfs_quota_us", str(quota).encode())
                write(self.cgroup / "cpu/cpu.cfs_period_us", str(period).encode())
                machine_info(str(self.cgroup))

    def test_remote_machine_executes_self_contained_probe_and_adds_machine_identity(self):
        write(self.cgroup / "cpu.max", b"350000 100000\n")
        common = load_vast_common()

        def shell(command, timeout):
            argv = shlex.split(command)
            self.assertEqual(argv[:2], ["python3", "-c"])
            self.assertEqual(timeout, 120)
            output = io.StringIO()
            script = argv[2].replace("'/sys/fs/cgroup'", repr(str(self.cgroup)))
            with redirect_stdout(output):
                exec(script, {})
            return output.getvalue()

        for kind, session, instance in (("colab", "test", None), ("vast", None, 12345)):
            with self.subTest(kind=kind), patch.object(common, "ssh_address", return_value=("192.0.2.10", 22222)), \
                    patch("minase_zero.runner.load_vast_common", return_value=common):
                remote = Remote(session, colab_config=Path("/tmp/colab-test.json") if kind == "colab" else None)
                remote.connect(kind, instance)
                with patch.object(remote, "shell", side_effect=shell):
                    info = remote.machine()
                expected = {"gpu": "NVIDIA RTX 4090", "gpu_memory_mib": 24564, "gpu_count": 1,
                            "cpu": "Test CPU", "nproc": 32, "cpus_available": 3, "kind": kind}
                if kind == "vast":
                    expected["vast_instance"] = 12345
                self.assertEqual(info, expected)


class CycleTests(RunnerCase):
    def saved_generation(self, root, cycle=1, *, threshold=0.0, complete=True):
        """Write a generation stage without invoking the runner or its launch double."""
        stem = f"cycles/cycle-{cycle:04d}/selfplay"
        previous = ("cycles/cycle-0000/model.onnx" if cycle == 1
                    else f"cycles/cycle-{cycle-1:04d}/train/model.onnx")
        write_json(root / stem / "config.json", {
            "generation_commit": GENERATION_COMMIT, "network_sha256": digest(self.root / previous),
            "start_position": "initial", "nn_backend": "tensorrt", "seed": cycle * 10**9,
            "games": 10, "chunk_games": 5, "simulations": 32, "resign_threshold": threshold,
        })
        write_json(root / stem / "launch.json", {"threads": 6, "threads_per_gpu": 6, "devices": 1})
        for index in range(2 if complete else 1):
            write(root / stem / f"chunk-{index:05d}.mnsd", b"teacher data")
            write_json(root / stem / f"chunk-{index:05d}.json", {"chunk": index})
        if complete:
            write_json(root / stem / "summary.json", {
                "games": 10, "training_positions": 1000, "target_positions": 1000,
                "chunks": 2, "training_files": ["chunk-00000.mnsd", "chunk-00001.mnsd"],
                "resign_calibration_games": [],
            })
            for suffix in (".out", ".err"):
                write(root / (stem + suffix), b"saved generation log\n")
        return stem

    def saved_training(self, root, cycle=1, *, lr=0.01):
        stem = f"cycles/cycle-{cycle:04d}/train"
        model = f"network {cycle}".encode()
        write(root / stem / "checkpoint.pt", f"checkpoint {cycle}".encode())
        write(root / stem / "model.onnx", model)
        write_json(
            root / stem / "summary.json",
            {
                "cycle": cycle,
                "lr": lr,
                "config": {
                    "batch_size": self.options.batch_size,
                    "micro_batch_size": self.options.micro_batch_size,
                    "lr": lr,
                    "lr_schedule": self.options.lr_schedule,
                    "sample_multiplier": self.options.sample_multiplier,
                    "weight_decay_targets": self.options.weight_decay_targets,
                },
                "network_sha256": hashlib.sha256(model).hexdigest(),
            },
        )
        write(root / (stem + ".log"), b"saved training log\n")
        return stem

    def assert_completed_training_rejects_changed_lr(self, location):
        options = replace(self.options, lr=0.04)
        self.saved_generation(self.root)
        out = self.saved_training(self.root if location == "nas" else self.remote_root, lr=0.04)
        if location == "remote":
            write(self.remote_root / (out + ".exit"), b"0\n")
        ledger_path = self.root / "seed-ledger.jsonl"
        seed_registration(ledger_path, "cycle-0001-gen", 10**9, 10)
        ledger = ledger_path.read_bytes()
        summary_path = self.root / out / "summary.json"
        original_summary = summary_path.read_bytes() if location == "nas" else None
        with self.assertRaisesRegex(ValueError, "learning rate.*0.04.*0.004"):
            self.execute(replace(options, lr=0.004))
        saved_summary = summary_path.read_bytes() if summary_path.exists() else None
        self.assertEqual(saved_summary, original_summary)
        self.assertFalse((self.root / "sessions.jsonl").exists())
        self.assertFalse((self.root / "cycles.jsonl").exists())
        self.assertFalse((self.root / "nets/cycle-0001.onnx").exists())
        self.assertEqual(ledger_path.read_bytes(), ledger)
        self.assertEqual(self.remote.starts, [])
        # 同じ学習率なら完了済みの結果を受け入れ、学習を繰り返さずに記録する。
        self.execute(options)
        row = json.loads((self.root / "cycles.jsonl").read_text())
        self.assertEqual(row["training_summary"]["lr"], 0.04)
        self.assertEqual((self.root / "nets/cycle-0001.onnx").read_bytes(), b"network 1")
        self.assertEqual(ledger_path.read_bytes(), ledger)
        self.assertEqual([Path(item[0]).name for item in self.remote.starts], ["check"])

    def test_completed_training_on_nas_rejects_changed_lr_before_cycle_record(self):
        self.assert_completed_training_rejects_changed_lr("nas")

    def test_completed_training_on_remote_rejects_changed_lr_before_cycle_record(self):
        self.assert_completed_training_rejects_changed_lr("remote")

    def test_completed_training_without_remote_job_rejects_changed_lr_before_cycle_record(self):
        self.assert_completed_training_rejects_changed_lr("remote_without_job")

    def test_new_training_rejects_mismatched_lr_before_cycle_record(self):
        def complete(stem, body):
            code = self.complete_job(stem, body)
            if stem.endswith("/train"):
                path = self.remote_root / stem / "summary.json"
                summary = json.loads(path.read_text())
                summary["lr"] = 0.04
                write_json(path, summary)
            return code

        self.remote.on_start = complete
        with self.assertRaisesRegex(ValueError, "learning rate.*0.04.*0.004"):
            self.execute(replace(self.options, lr=0.004))
        self.assertFalse((self.root / "cycles/cycle-0001/train/summary.json").exists())
        self.assertFalse((self.root / "sessions.jsonl").exists())
        self.assertFalse((self.root / "cycles.jsonl").exists())
        self.assertEqual([Path(item[0]).name for item in self.remote.starts], ["selfplay", "train"])

    def assert_calibration_survives_resume(self, stage):
        # 3,466局の最小値0.04で、最初の7候補だけが0.05以下になり、閾値は0.035になる。
        self.summary(1, "selfplay", {
            "games": 34660, "training_positions": 3466000, "training_files": ["chunk-00000.mnsd"],
            "resign_calibration_games": [{"game": 10 * index + 1, "result": "black",
                                          "min_value_black": 0.04, "min_value_white": 0}
                                         for index in range(3466)],
        })
        for name, content in (("selfplay/chunk-00000.mnsd", b"previous data"),
                              ("train/model.onnx", b"previous network"),
                              ("train/checkpoint.pt", b"previous checkpoint")):
            write(self.root / "cycles/cycle-0001" / name, content)
        options = replace(self.options, first_cycle=2, last_cycle=2, cycle1_reference_summary=None,
                          replay_buffer_games=40000)
        stem = self.saved_generation(self.root, 2, threshold=0.035, complete=stage != "chunks")
        if stage == "training":
            self.saved_training(self.root, 2)
        marker = self.root / stem / "chunk-00000.json"
        saved = marker.read_bytes()
        ledger_path = self.root / "seed-ledger.jsonl"
        seed_registration(ledger_path, "cycle-0002-gen", 2 * 10**9, 10)
        ledger = ledger_path.read_bytes()
        self.execute(options)
        starts = [Path(stem).name for stem, _, _, _ in self.remote.starts]
        self.assertEqual(starts, {
            "chunks": ["selfplay", "train", "check"], "generation": ["train", "check"], "training": ["check"],
        }[stage])
        if stage == "chunks":
            command = shlex.split(self.remote.starts[0][1])
            self.assertEqual(command[command.index("--resign-threshold") + 1], "0.035")
            self.assertNotIn("--playthrough-percent", command)
            self.assertIn(stem + "/chunk-00000.mnsd", self.remote.uploads)
            self.assertIn(stem + "/chunk-00000.json", self.remote.uploads)
        self.execute(options)
        self.assertEqual([Path(stem).name for stem, _, _, _ in self.remote.starts], starts)
        self.assertEqual(marker.read_bytes(), saved)
        self.assertEqual(ledger_path.read_bytes(), ledger)
        self.assertEqual((self.root / "nets/cycle-0002.onnx").read_bytes(), b"network 2")
        rows = [json.loads(line) for line in (self.root / "cycles.jsonl").read_text().splitlines()]
        self.assertEqual(len(rows), 1)
        calibration = rows[0]["resign_calibration"]
        self.assertEqual(calibration["threshold"], 0.035)
        self.assertEqual(calibration["games"], 3466)
        decay = (4999 / 5000)**3466
        expected = [0.10 * decay] * 7 + [1 - 0.90 * decay] * 57
        self.assertEqual(len(calibration["estimates"]), 64)
        for index, (estimate, target) in enumerate(zip(calibration["estimates"], expected, strict=True)):
            self.assertAlmostEqual(estimate, target, delta=1e-13, msg=f"estimate {index}")
        self.assertEqual(rows[0]["generation"]["resign_threshold"], calibration["threshold"])

    def test_calibration_survives_resume_after_committed_chunks(self):
        self.assert_calibration_survives_resume("chunks")

    def test_calibration_survives_resume_after_generation(self):
        self.assert_calibration_survives_resume("generation")

    def test_calibration_survives_resume_after_training(self):
        self.assert_calibration_survives_resume("training")

    def test_vast_cycles_record_machine_and_devices_without_balance_queries(self):
        self.remote.hardware.update(gpu_count=4, cpus_available=18, nproc=32)
        options = replace(self.options, machine="vast", vast_instance=12345, session=None, colab_config=None, cycle_cu=None,
                          threads_per_gpu=4, batch_size=1024, last_cycle=2)
        common = load_vast_common()
        # 接続先の確定は実物を通し、転送とジョブは一時ディレクトリ内で実行する。
        with patch.object(common, "ssh_address", return_value=("192.0.2.10", 22222)) as address, \
                patch("minase_zero.runner.load_vast_common", return_value=common), \
                patch.object(self.remote, "connect", side_effect=lambda kind, instance: Remote.connect(self.remote, kind, instance)), \
                patch.object(self.remote, "usage", side_effect=AssertionError("vast must not query a balance")):
            self.execute(options)
        address.assert_called_once_with(12345, 600)
        self.assertEqual(self.remote.machine_calls, 1)
        self.assertEqual(self.remote.existence_checks[0], VAST_FIXTURE)
        rows = [json.loads(line) for line in (self.root / "cycles.jsonl").read_text().splitlines()]
        intervals = [json.loads(line) for line in (self.root / "sessions.jsonl").read_text().splitlines()]
        self.assertEqual([row["cycle"] for row in rows], [1, 2])
        for row, interval in zip(rows, intervals):
            self.assertEqual(row["machine"], {
                "gpu": "NVIDIA L4", "gpu_memory_mib": 23034, "gpu_count": 4,
                "cpu": "Test CPU", "nproc": 32, "cpus_available": 18,
                "kind": "vast", "vast_instance": 12345,
            })
            self.assertEqual(row["nn_cp_per_logit"], 850.5)
            self.assertEqual(interval["nn_cp_per_logit"], 850.5)
            self.assertEqual(row["interval"], interval)
            self.assertEqual(interval["machine_kind"], "vast")
            self.assertEqual(interval["vast_instance"], 12345)
            for absent in ("session", "start_balance", "end_balance", "balance_difference", "balance_increased"):
                self.assertNotIn(absent, interval)
            self.assertEqual(row["generation"]["threads"], 16)
            self.assertEqual(row["generation"]["threads_per_gpu"], 4)
            self.assertEqual(row["generation"]["devices"], 4)
        self.assertEqual(intervals[1]["started_at"], intervals[0]["ended_at"])
        for stem, body, _, _ in self.remote.starts:
            if stem.endswith("/check"):
                continue
            command = shlex.split(body)
            if "zero-selfplay" in command:
                self.assertEqual(command[0], "/workspace/src/target/release/minase")
                self.assertEqual(command[command.index("--threads") + 1], "16")
                self.assertEqual(command[command.index("--devices") + 1], "4")
            else:
                self.assertEqual(command[:13], [
                    "uv", "run", "--frozen", "--project", "/workspace/src/tools/train/zero", "torchrun",
                    "--standalone", "--nproc-per-node", "4", "-m", "minase_zero", "train", "--init",
                ])
                self.assertEqual(command[command.index("--replay-threads") + 1], "4")
                self.assertEqual(command[command.index("--micro-batch-size") + 1], "256")
        commands = [json.loads(line) for line in (self.remote_root / "commands.jsonl").read_text().splitlines()]
        self.assertEqual(len(commands), 26)
        for command in commands:
            if "fixture-eval" in command:
                self.assertEqual(command[:7], ["run", "--frozen", "--project", "/workspace/src/tools/train/zero",
                                               "python", "-m", "minase_zero"])
                self.assertEqual(command[command.index("--fixture") + 1], VAST_FIXTURE)
            elif "--candidate" in command:
                self.assertEqual(command[:6], ["run", "--frozen", "--project", "/workspace/src/tools/train/zero",
                                               "python", "/workspace/src/tools/train/zero/nn_compare.py"])
            else:
                self.assertEqual(command, ["--protocol", "usi", "--search", "mcts"])
        self.assert_usi_commands("/workspace/cache", (1, 2))

    def test_vast_deadline_rejects_overrun_and_accepts_equality_without_querying_balance(self):
        options = replace(self.options, machine="vast", vast_instance=12345, session=None, colab_config=None, cycle_cu=None,
                          deadline=NOW + timedelta(minutes=40, microseconds=-1))
        with patch.object(self.remote, "usage", side_effect=AssertionError("vast must not query a balance")):
            self.execute(options)
            self.assertEqual(self.remote.starts, [])
            self.assertEqual(self.remote.machine_calls, 0)
            self.assertFalse((self.root / "cycles.jsonl").exists())
            self.execute(replace(options, deadline=NOW + timedelta(minutes=40)))
        self.assertEqual(len(self.remote.starts), 3)
        self.assertEqual(json.loads((self.root / "cycles.jsonl").read_text())["cycle"], 1)

    def test_generation_rejects_threads_above_available_cpus_and_accepts_equality(self):
        options = replace(self.options, threads_per_gpu=4, batch_size=1024)
        self.remote.hardware.update(gpu_count=4, cpus_available=15)
        with self.assertRaisesRegex(ValueError, "threads.*CPU"):
            self.execute(options)
        self.assertEqual(self.remote.starts, [])
        self.assertEqual(self.remote.uploads, [])
        self.remote.hardware["cpus_available"] = 16
        self.execute(options)
        command = shlex.split(self.remote.starts[0][1])
        self.assertEqual(command[command.index("--threads") + 1], "16")
        self.assertEqual(command[command.index("--devices") + 1], "4")

    def test_vast_resumes_colab_checkpoint_without_repeating_completed_generation(self):
        complete = self.remote.on_start

        def interrupt_training(stem, body):
            if stem.endswith("/train"):
                write(self.remote_root / stem / "checkpoint.pt", b"partial checkpoint")
                return 9
            return complete(stem, body)

        self.remote.on_start = interrupt_training
        colab_options = replace(self.options, micro_batch_size=64)
        with self.assertRaises(RuntimeError):
            self.execute(colab_options)
        ledger = (self.root / "seed-ledger.jsonl").read_bytes()
        shutil.rmtree(self.remote_root)
        self.remote_root.mkdir()
        self.remote = FakeRemote(self.remote_root)
        self.remote.hardware.update(gpu_count=4, cpus_available=18)
        self.remote.on_start = self.complete_job
        # 生成済みなので、新しい機械で生成する場合のCPU上限は検査しない。
        options = replace(colab_options, machine="vast", vast_instance=12345, session=None, colab_config=None, cycle_cu=None,
                          threads_per_gpu=10)
        self.execute(options)
        self.assertEqual([Path(item[0]).name for item in self.remote.starts], ["train", "check"])
        self.assertEqual(shlex.split(self.remote.starts[0][1]), [
            "uv", "run", "--frozen", "--project", "/workspace/src/tools/train/zero", "torchrun",
            "--standalone", "--nproc-per-node", "4", "-m", "minase_zero", "train",
            "--resume", "cycles/cycle-0001/train", "--device", "cuda", "--replay-threads", "4", "--lr", "0.01",
        ])
        self.assertEqual((self.root / "seed-ledger.jsonl").read_bytes(), ledger)
        row = json.loads((self.root / "cycles.jsonl").read_text())
        self.assertEqual(row["machine"]["vast_instance"], 12345)
        self.assertEqual(
            {key: row["generation"][key] for key in ("threads", "threads_per_gpu", "devices")},
            {"threads": 6, "threads_per_gpu": 6, "devices": 1},
        )

    def test_failed_first_start_does_not_record_hardware_before_generation(self):
        options = replace(self.options, micro_batch_size=64, threads_per_gpu=3)
        self.remote.hardware.update(gpu_count=4)
        with patch.object(self.remote, "start", side_effect=RuntimeError("launch rejected")):
            with self.assertRaisesRegex(RuntimeError, "launch rejected"):
                self.execute(options)
        self.remote = FakeRemote(self.remote_root)
        self.remote.on_start = self.complete_job
        self.execute(replace(options, threads_per_gpu=5))

        generation = json.loads((self.root / "cycles.jsonl").read_text())["generation"]
        self.assertEqual(
            {key: generation[key] for key in ("threads", "threads_per_gpu", "devices")},
            {"threads": 5, "threads_per_gpu": 5, "devices": 1},
        )

    def test_saved_generation_config_without_launch_record_prevents_restart(self):
        for location in (self.root, self.remote_root):
            with self.subTest(location=location):
                stem = self.saved_generation(location, complete=False)
                (location / stem / "launch.json").unlink()
                with patch.object(self.remote, "start") as start:
                    with self.assertRaises(GenerationLaunchSettingsError):
                        self.execute(self.options)
                    start.assert_not_called()
                (self.root / stem / "config.json").unlink()

    def test_training_resume_rejects_missing_or_invalid_generation_hardware(self):
        stem = self.saved_generation(self.root)
        path = self.root / stem / "launch.json"
        for contents in (None, b"{", b'{"threads": 6, "devices": 1}'):
            with self.subTest(contents=contents):
                if contents is None:
                    path.unlink(missing_ok=True)
                else:
                    write(path, contents)
                with self.assertRaisesRegex(ValueError, "generation launch settings"):
                    self.execute(self.options)
                self.assertEqual(self.remote.starts, [])
                self.assertFalse((self.root / "cycles.jsonl").exists())

    def test_start_position_reaches_generation_and_cycle_record(self):
        self.execute(replace(self.options, start_position="shuffled-setup"))
        row = json.loads((self.root / "cycles.jsonl").read_text())
        self.assertEqual(row["generation_seed_offset"], 0)
        self.assertEqual(row["generation"]["seed"], 1_000_000_000)
        commands = [shlex.split(body) for stem, body, _, _ in self.remote.starts if "/selfplay" in stem]
        self.assertEqual(len(commands), 1)
        self.assertEqual([command[command.index("--start-position") + 1] for command in commands],
                         ["shuffled-setup"])
        self.assertEqual(row["generation"]["start_position"], "shuffled-setup")

    def test_generation_seed_interval_overflow_leaves_ledger_unchanged(self):
        write_json(self.reference, {"games": 1, "training_positions": 1})
        ledger = self.root / "seed-ledger.jsonl"
        before = ledger.read_bytes()
        options = replace(self.options, generation_seed_offset=300_000_000, target_positions=700_000_001)
        with self.assertRaisesRegex(ValueError, "generation seed range"):
            self.execute(options)
        self.assertEqual(ledger.read_bytes(), before)
        self.assertEqual(self.remote.starts, [])

    def test_generation_seed_interval_accepts_exact_upper_boundary(self):
        write_json(self.reference, {"games": 1, "training_positions": 1})
        options = replace(self.options, generation_seed_offset=300_000_000, target_positions=700_000_000)
        with patch.object(Runner, "generation", side_effect=RuntimeError("generation reached")):
            with self.assertRaisesRegex(RuntimeError, "generation reached"):
                self.execute(options)
        row = json.loads((self.root / "seed-ledger.jsonl").read_text())
        self.assertEqual((row["seed"], row["games"]), (1_300_000_000, 700_000_000))

    def test_new_training_sends_manifest_with_replay_buffer(self):
        self.runner.run()
        row = json.loads((self.root / "cycles.jsonl").read_text())
        manifest = "cycles/cycle-0001/train-data.json"
        for root in (self.root, self.remote_root):
            self.assertEqual(json.loads((root / manifest).read_text()), row["training_files"])
        self.assertIn(manifest, self.remote.uploads)
        batches = [files for files, _ in self.remote.hash_batches if manifest in files]
        self.assertEqual(batches, [[*row["training_files"], manifest]])
        command = shlex.split(next(body for stem, body, _, _ in self.remote.starts if stem.endswith("/train")))
        self.assertEqual(command[command.index("--data-list") + 1], manifest)
        self.assertNotIn("--data", command)

    def setUp(self):
        super().setUp()
        (self.root / "seed-ledger.jsonl").touch()
        self.compare_failure = False
        self.remote.on_start = self.complete_job
        self.tool = self.directory / "fake-tool"
        write(self.tool, b'''#!/usr/bin/env python3
import json, pathlib, sys
args = sys.argv[1:]
with open('commands.jsonl', 'a') as output:
    output.write(json.dumps(args) + '\\n')
if any(arg.endswith('/nn_compare.py') for arg in args):
    print(json.dumps({'positions': 288, 'max_value_abs_diff': 0.00001}))
    failure = pathlib.Path('fail-comparison')
    if failure.exists():
        name = 'cpu-b7.json'
        sys.exit(1 if args[args.index('--candidate') + 1].endswith(name) else 0)
    sys.exit(0)
engine = args == ['--protocol', 'usi', '--search', 'mcts']
if engine:
    commands = sys.stdin.read().splitlines()
    with open('usi-input.jsonl', 'a') as output:
        output.write(json.dumps(commands) + '\\n')
    paths = [line.removeprefix('nn-eval out ') for line in commands if line.startswith('nn-eval out ')]
    assert len(paths) == 1
    out = pathlib.Path(paths[0])
else:
    out = pathlib.Path(args[args.index('--out') + 1])
out.parent.mkdir(parents=True, exist_ok=True)
out.write_text(json.dumps({'network_sha256': 'test-network', 'positions': []}) + '\\n')
if engine:
    if not pathlib.Path('missing-end').exists():
        print('info string end')
    if pathlib.Path('fail-engine').exists():
        sys.exit(9)
''')
        self.tool.chmod(0o755)

    def assert_usi_commands(self, cache, cycles):
        actual = [json.loads(line) for line in (self.remote_root / "usi-input.jsonl").read_text().splitlines()]
        expected = []
        for cycle in cycles:
            path = f"cycles/cycle-{cycle:04d}"
            for batch in (1, 7, 256):
                for backend, label in (("cpu", "cpu"), ("tensorrt", "trt")):
                    commands = ["usi", "setoption name RuleSet value lishogi",
                                f"setoption name NnModel value {path}/train/model.onnx",
                                "setoption name NnCpPerLogit value 850.5",
                                f"setoption name NnBackend value {backend}",
                                f"setoption name NnBatchSize value {batch}"]
                    if backend == "tensorrt":
                        commands.append(f"setoption name NnCacheDir value {cache}/nn-eval")
                    expected.append([*commands, "isready", f"nn-eval out {path}/check/{label}-b{batch}.json", "quit"])
        self.assertEqual(actual, expected)

    def test_missing_diagnostic_end_fails_check_and_blocks_next_cycle(self):
        write(self.remote_root / "missing-end", b"")
        with self.assertRaisesRegex(RuntimeError, "network check exited 1"):
            self.execute(replace(self.options, last_cycle=2))
        self.assertFalse((self.root / "cycles.jsonl").exists())
        self.assertFalse((self.root / "nets/cycle-0001.onnx").exists())
        self.assertEqual([Path(item[0]).name for item in self.remote.starts], ["selfplay", "train", "check"])
        self.assertNotIn("info string end", (self.root / "cycles/cycle-0001/check/cpu-b1.usi.log").read_text())

    def test_engine_nonzero_exit_fails_check_even_with_end(self):
        write(self.remote_root / "fail-engine", b"")
        with self.assertRaisesRegex(RuntimeError, "network check exited 1"):
            self.execute(replace(self.options, last_cycle=2))
        self.assertFalse((self.root / "cycles.jsonl").exists())
        self.assertFalse((self.root / "nets/cycle-0001.onnx").exists())
        self.assertEqual([Path(item[0]).name for item in self.remote.starts], ["selfplay", "train", "check"])
        self.assertEqual((self.root / "cycles/cycle-0001/check/cpu-b1.usi.log").read_text(), "info string end\n")

    def test_check_rejects_newlines_in_paths_before_starting(self):
        for newline in ("\n", "\r"):
            with self.subTest(newline=newline):
                with patch.object(self.runner.paths, "cache", f"/cache{newline}quit"):
                    for name in ("checkpoint.pt", "model.onnx"):
                        write(self.root / "cycles/cycle-0001/train" / name, b"training artifact")
                    with self.assertRaisesRegex(ValueError, "USI paths must not contain a newline"):
                        self.runner.checking(1)
                cycle = f"cycles{newline}quit"
                with patch.object(Options, "cycle_path", return_value=cycle):
                    for name in ("checkpoint.pt", "model.onnx"):
                        write(self.root / cycle / "train" / name, b"training artifact")
                    with self.assertRaisesRegex(ValueError, "USI paths must not contain a newline"):
                        self.runner.checking(1)
        self.assertEqual(self.remote.starts, [])

    def test_check_quotes_shell_characters_and_preserves_spaces_in_usi_paths(self):
        cache = "/cache with spaces/'$`literal`"
        with patch.object(self.runner.paths, "cache", cache):
            body = self.runner.check_script(1)
            self.assertEqual(self.complete_job("cycles/cycle-0001/check", body), 0)
        self.assert_usi_commands(cache, (1,))

    def complete_job(self, stem, body):
        if stem.endswith("/check"):
            if self.compare_failure:
                write(self.remote_root / "fail-comparison", b"")
            script = body.replace(self.remote.paths.engine, shlex.quote(str(self.tool)))
            script = script.replace("uv run", shlex.quote(str(self.tool)) + " run")
            result = subprocess.run(["bash", "-eu", "-o", "pipefail", "-c", script], cwd=self.remote_root,
                                    capture_output=True, text=True, timeout=20)
            self.assertIn(result.returncode, (0, 1), result.stderr)
            return result.returncode
        command = shlex.split(body)
        if "zero-selfplay" in command:
            value = lambda flag: command[command.index(flag) + 1]
            count, chunk = int(value("--games")), int(value("--chunk-games"))
            config = {"generation_commit": value("--generation-commit"),
                      "network_sha256": digest(self.remote_root / value("--nn-model")),
                      "start_position": value("--start-position"), "nn_backend": "tensorrt", "seed": int(value("--seed")), "games": count,
                      "chunk_games": chunk, "simulations": int(value("--simulations")),
                      "resign_threshold": float(value("--resign-threshold"))}
            write_json(self.remote_root / stem / "config.json", config)
            files = []
            for index in range((count + chunk - 1) // chunk):
                name = f"chunk-{index:05d}"
                write(self.remote_root / stem / (name + ".mnsd"), b"teacher data")
                write_json(self.remote_root / stem / (name + ".json"), {"chunk": index})
                files.append(name + ".mnsd")
            summary = {"games": count, "training_positions": count * 100, "training_files": files,
                       "target_positions": int(value("--target-positions")), "chunks": (count + chunk - 1) // chunk,
                       "resign_calibration_games": [{"game": g, "result": "black",
                                                     "min_value_black": 0.5, "min_value_white": 0.1}
                                                    for g in range(1, count + 1, 10)],
                       "win_reason_royal_capture": count, "draw_reason_max_ply": 0}
            write_json(self.remote_root / stem / "summary.json", summary)
        elif "train" in command:
            cycle = int(Path(stem).parent.name.removeprefix("cycle-"))
            write(self.remote_root / stem / "checkpoint.pt", f"checkpoint {cycle}".encode())
            write(self.remote_root / stem / "model.onnx", f"network {cycle}".encode())
            summary = {
                "cycle": cycle, "network_sha256": digest(self.remote_root / stem / "model.onnx"),
                "lr": float(command[command.index("--lr") + 1]),
                "provenance": {"trainer_commit": TRAINER_COMMIT, "environment_commit": TRAINER_COMMIT},
                "diagnostics": {"validation": {"value_result": 0.7},
                                "latest_training_sample": {"value_result": 0.6}},
                "sample_count": 900, "sample_sha256": "d" * 64, "completed_steps": 4,
            }
            if "--latest-data" in command:
                summary["latest_data"] = command[command.index("--latest-data") + 1:command.index("--out-dir")]
                summary["provenance"]["trainer_commit"] = command[command.index("--trainer-commit") + 1]
                value = lambda flag: command[command.index(flag) + 1]
                summary["config"] = {
                    "batch_size": int(value("--batch-size")),
                    "micro_batch_size": int(value("--micro-batch-size")),
                    "lr": float(value("--lr")),
                    "lr_schedule": value("--lr-schedule"),
                    "sample_multiplier": int(value("--sample-multiplier")),
                    "weight_decay_targets": value("--weight-decay-targets"),
                }
            else:
                active = getattr(self, "_active_options", self.options)
                summary["config"] = {
                    "batch_size": active.batch_size,
                    "micro_batch_size": active.micro_batch_size,
                    "lr": float(command[command.index("--lr") + 1]),
                    "lr_schedule": active.lr_schedule,
                    "sample_multiplier": active.sample_multiplier,
                    "weight_decay_targets": active.weight_decay_targets,
                }
            write_json(self.remote_root / stem / "summary.json", summary)
        else:
            raise AssertionError(body)
        return 0

    def test_unsupported_teacher_stats_stops_before_any_remote_command(self):
        write(self.options.minase, b"#!/bin/sh\nexit 2\n")
        with self.assertRaises(RuntimeError):
            self.runner.run()
        self.assertEqual(self.remote.existence_checks, [])
        self.assertEqual(self.remote.machine_calls, 0)
        self.assertEqual(len(self.remote.balances), 4)
        self.assertEqual(self.remote.starts, [])
        self.assertFalse((self.remote_root / "commands.jsonl").exists())
        self.assertFalse((self.root / "cycles.jsonl").exists())

    def test_missing_remote_fixture_stops_before_cycle_work(self):
        self.remote.source_files.remove(FIXTURE)
        with self.assertRaises(RuntimeError) as error:
            self.runner.run()
        self.assertIn(FIXTURE, str(error.exception))
        self.assertIn(TRAINER_COMMIT, str(error.exception))
        self.assertEqual(self.remote.existence_checks, [FIXTURE])
        self.assertEqual(self.remote.machine_calls, 0)
        self.assertEqual(len(self.remote.balances), 4)
        self.assertEqual(self.remote.starts, [])
        self.assertFalse((self.remote_root / "commands.jsonl").exists())
        self.assertFalse((self.root / "cycles.jsonl").exists())

    def test_complete_cycle_records_spans_and_one_clock_per_monitored_job(self):
        stems = [f"cycles/cycle-0001/{stage}" for stage in ("selfplay", "train", "check")]
        self.remote.states[stems[0]] = ["new", "running", 0]
        connection = colab_remote("local")
        connection.trace = self.remote.trace
        now = 100

        def shell(script, timeout, input_text=None):
            nonlocal now
            if script == "date +%s.%N":
                now += 2
                return "1700000000.123456789\n"
            stem = next(stem for stem in stems if stem + ".exit" in script)
            state = str(self.remote._state(stem))
            if input_text is None:
                return state + "\n"
            watch = shlex.split(script)[4]
            names = self.remote.files(watch) if watch else []
            return json.dumps([state, names])

        with (patch.object(runner_module, "time") as clock,
              patch.object(connection, "shell", side_effect=shell),
              patch.object(self.remote, "status", connection.status),
              patch.object(self.remote, "wait", connection.wait),
              patch.object(self.remote, "clock", connection.clock)):
            clock.time.side_effect = lambda: now
            self.runner.run()
        clock.sleep.assert_not_called()
        self.assertEqual(json.loads((self.root / "cycles.jsonl").read_text())["cycle"], 1)
        rows = [json.loads(line) for line in (self.root / "cycles-trace.jsonl").read_text().splitlines()]
        spans = [row for row in rows if row["event"] == "span"]
        kinds = {row["kind"] for row in spans}
        self.assertTrue({"receive", "send", "status", "start", "local"} <= kinds)
        self.assertNotIn("sleep", kinds)
        self.assertEqual(
            [(row["event"], Path(row.get("stem", row.get("label", ""))).name, row.get("result"))
             for row in rows if row["event"] == "clock" or row.get("kind") == "status"],
            [("span", "selfplay", "new"), ("clock", "selfplay", None),
             ("span", "selfplay", "running"), ("span", "selfplay", 0),
             ("span", "train", "new"), ("clock", "train", None), ("span", "train", 0),
             ("span", "check", "new"), ("clock", "check", None), ("span", "check", 0)],
        )
        self.assertTrue(all(row["ok"] is True for row in spans))
        clocks = [row for row in rows if row["event"] == "clock"]
        self.assertEqual([row["stem"] for row in clocks], stems)
        for index, row in enumerate(clocks):
            self.assertAlmostEqual(row["remote"], 1700000000.123456789, places=6)
            self.assertEqual((row["started"], row["ended"]), (100 + 2 * index, 102 + 2 * index))
        for row in rows:
            self.assertEqual(row["cycle"], 1)
            self.assertLessEqual(row["started"], row["ended"])

    def test_trace_write_error_stops_cycle_before_launching_a_job(self):
        (self.root / "cycles-trace.jsonl").mkdir()
        with self.assertRaises(IsADirectoryError):
            self.runner.run()
        self.assertEqual(self.remote.starts, [])
        self.assertFalse((self.root / "cycles.jsonl").exists())

    def test_two_cycles_record_provenance_checks_cost_and_immutable_networks(self):
        def before_download(relative, target):
            if "/train/" in relative:
                cycle = relative.split("/")[1]
                self.assertFalse((self.root / "cycles" / cycle / "train/summary.json").exists())

        def complete(stem, body):
            status = self.complete_job(stem, body)
            if stem.endswith("/check") and status == 0:
                index = int(stem.split("/")[1].removeprefix("cycle-")) - 1
                write(self.remote_root / stem / "elapsed-seconds", f"{(7, 13)[index]}\n".encode())
                self.clock.now.return_value = NOW + timedelta(minutes=(5, 12)[index])
            if stem == "cycles/cycle-0001/selfplay":
                path = self.remote_root / stem / "summary.json"
                summary = json.loads(path.read_text())
                write_json(path, {**summary, "training_positions": 2500})
            return status

        self.remote.on_start = complete
        self.remote.on_download = before_download
        self.remote.balances = [100.0, 98.0, 97.5, 96.0]
        args = self.arguments()
        for flag, value in (("--last-cycle", "2"), ("--target-positions", "1000"),
                            ("--chunks", "2"), ("--session", "test-session")):
            args[args.index(flag) + 1] = value
        with patch("minase_zero.__main__.Remote", return_value=self.remote):
            result = invoke_main(main, args)
        self.assertEqual(result.returncode, 0, result.stderr)
        rows = [json.loads(line) for line in (self.root / "cycles.jsonl").read_text().splitlines()]
        intervals = [json.loads(line) for line in (self.root / "sessions.jsonl").read_text().splitlines()]
        self.assertEqual([row["cycle"] for row in rows], [1, 2])
        self.assertEqual(self.remote.machine_calls, 1)
        self.assertEqual([row["generation"]["resign_threshold"] for row in rows], [0.0, 0.0])
        self.assertEqual([row["generation"]["seed"] for row in rows], [1000000000, 2000000000])
        self.assertEqual([row["generation"]["network"] for row in rows],
                         ["cycles/cycle-0000/model.onnx", "cycles/cycle-0001/train/model.onnx"])
        self.assertEqual(rows[1]["resign_calibration"]["games"], 1)
        self.assertEqual(rows[0]["generation"]["games"], 10)
        self.assertEqual(rows[0]["generation"]["chunk_games"], 5)
        self.assertEqual([row["generation"]["target_positions"] for row in rows], [1000, 1000])
        self.assertEqual([row["generation"]["threads"] for row in rows], [6, 6])
        self.assertEqual([row["generation"]["threads_per_gpu"] for row in rows], [6, 6])
        self.assertEqual([row["generation"]["devices"] for row in rows], [1, 1])
        commands = [shlex.split(body) for stem, body, _, _ in self.remote.starts if stem.endswith("/selfplay")]
        self.assertEqual([command[command.index("--games") + 1] for command in commands], ["10", "4"])
        self.assertEqual([command[command.index("--resign-threshold") + 1] for command in commands], ["0.0", "0.0"])
        self.assertTrue(all("--playthrough-percent" not in command for command in commands))
        self.assertEqual([command[command.index("--threads") + 1] for command in commands], ["6", "6"])
        self.assertEqual([command[command.index("--devices") + 1] for command in commands], ["1", "1"])
        self.assertEqual([command[command.index("--target-positions") + 1] for command in commands], ["1000", "1000"])
        self.assertEqual([command[command.index("--nn-model") + 1] for command in commands],
                         [row["generation"]["network"] for row in rows])
        self.assertEqual(len(rows[1]["training_files"]), 4)
        self.assertEqual(len(rows[1]["teacher_stats"]["files"]), 2)
        self.assertEqual(rows[0]["teacher_stats"]["game_length_plies"], {"p50": 100, "p90": 120, "p99": 140})
        self.assertEqual([row["generation_commit"] for row in rows], [GENERATION_COMMIT, GENERATION_COMMIT])
        self.assertEqual([row["trainer_commit"] for row in rows], [TRAINER_COMMIT, TRAINER_COMMIT])
        self.assertEqual([row["replay_buffer_cycles"] for row in rows], [[1], [1, 2]])
        self.assertEqual([row["replay_buffer_games"] for row in rows], [1500000, 1500000])
        self.assertEqual(rows[0]["training_summary"]["provenance"]["trainer_commit"], TRAINER_COMMIT)
        self.assertEqual(rows[0]["selfplay_summary"]["win_reason_royal_capture"], 10)
        self.assertEqual(rows[0]["machine"], {
            "gpu": "NVIDIA L4", "gpu_memory_mib": 23034, "gpu_count": 1,
            "cpu": "Test CPU", "nproc": 12, "cpus_available": 12, "kind": "colab",
        })
        self.assertEqual([row["machine_kind"] for row in intervals], ["colab", "colab"])
        self.assertEqual([row["session"] for row in intervals], ["test-session", "test-session"])
        self.assertEqual([row["balance_difference"] for row in intervals], [2, 2])
        self.assertEqual(
            [(row["started_at"], row["ended_at"]) for row in intervals],
            [(NOW.isoformat(), (NOW + timedelta(minutes=5)).isoformat()),
             ((NOW + timedelta(minutes=5)).isoformat(), (NOW + timedelta(minutes=12)).isoformat())],
        )
        self.assertEqual(
            [(row["start_balance"], row["end_balance"]) for row in intervals],
            [(100.0, 98.0), (98.0, 96.0)],
        )
        for record in [*rows, *intervals]:
            self.assertEqual(record["lr"], 0.01)
        for row in rows:
            self.assertEqual(row["training_summary"], json.loads(
                (self.root / f"cycles/cycle-{row['cycle']:04d}/train/summary.json").read_text()))
            command = shlex.split(next(body for stem, body, _, _ in self.remote.starts
                                       if stem == f"cycles/cycle-{row['cycle']:04d}/train"))
            manifest = command[command.index("--data-list") + 1]
            data = json.loads((self.remote_root / manifest).read_text())
            self.assertNotIn("--data", command)
            latest = command[command.index("--latest-data") + 1:command.index("--out-dir")]
            self.assertEqual(data, row["training_files"])
            self.assertEqual(latest, row["teacher_stats"]["files"])
            self.assertEqual(latest, data[-len(latest):])
            self.assertEqual([(r["backend"], r["batch"], r["exit_code"]) for r in row["checks"]["results"]],
                             [("cpu", 1, 0), ("trt", 1, 0), ("cpu", 7, 0), ("trt", 7, 0), ("cpu", 256, 0), ("trt", 256, 0)])
            self.assertEqual(set(row["elapsed_seconds"]), {"generation", "training", "checking"})
        self.assertEqual([row["checks"]["elapsed_seconds"] for row in rows], [7, 13])
        check_commands = [json.loads(line) for line in (self.remote_root / "commands.jsonl").read_text().splitlines()]
        self.assertEqual(len(check_commands), 26)
        first_commands = check_commands[:13]
        fixture = first_commands[0]
        self.assertEqual(fixture[fixture.index("fixture-eval"):], [
            "fixture-eval", "--checkpoint", "cycles/cycle-0001/train/checkpoint.pt", "--onnx", "cycles/cycle-0001/train/model.onnx",
            "--fixture", FIXTURE, "--out", "cycles/cycle-0001/check/pytorch.json",
        ])
        flags = ("--reference", "--candidate", "--policy", "--policy-tolerance", "--value-tolerance")
        self.assertCountEqual(
            [tuple(command[command.index(flag) + 1] for flag in flags)
             for command in check_commands if any(arg.endswith("/nn_compare.py") for arg in command)],
            [(f"cycles/cycle-{cycle:04d}/check/pytorch.json",
              f"cycles/cycle-{cycle:04d}/check/{backend}-b{batch}.json", policy, tolerance, tolerance)
             for cycle in (1, 2) for batch in (1, 7, 256)
             for backend, policy, tolerance in (("cpu", "fp16-logits", "1e-4"), ("trt", "probabilities", "5e-2"))],
        )
        self.assertEqual(
            [command for command in first_commands[1:] if "--candidate" not in command],
            [["--protocol", "usi", "--search", "mcts"]] * 6,
        )
        self.assert_usi_commands("/content/cache", (1, 2))
        for cycle, row in enumerate(rows, 1):
            target = self.root / f"nets/cycle-{cycle:04d}.onnx"
            self.assertEqual(target.read_bytes(), f"network {cycle}".encode())
            self.assertEqual(target.stat().st_mode & 0o222, 0)
            self.assertEqual(row["network_sha256"], digest(target))
            self.assertEqual(row["training_summary"]["network_sha256"], digest(target))
        start_count = len(self.remote.starts)
        self.execute(replace(self.options, last_cycle=2))
        self.assertEqual(len(self.remote.starts), start_count)

    def test_branch_cycles_keep_outputs_records_seeds_and_networks_separate(self):
        self.execute(replace(self.options, last_cycle=2))
        unchanged = {path: path.read_bytes() for path in self.root.rglob("*")
                     if path.is_file() and path.name != "seed-ledger.jsonl"}
        self.remote.balances = [100, 98, 98, 96]
        before = len(self.remote.starts)
        options = replace(self.options, cycles_dir=Path("cycles-branch"), generation_seed_offset=300_000_000, branch_from=1,
                          first_cycle=2, last_cycle=3, cycle1_reference_summary=None,
                          replay_buffer_games=2500)
        self.execute(options)
        rows = [json.loads(line) for line in (self.root / "cycles-branch.jsonl").read_text().splitlines()]
        intervals = [json.loads(line) for line in (self.root / "cycles-branch-sessions.jsonl").read_text().splitlines()]
        self.assertEqual([row["cycle"] for row in rows], [2, 3])
        self.assertEqual([row["generation"]["network"] for row in rows], [
            "cycles/cycle-0001/train/model.onnx", "cycles-branch/cycle-0002/train/model.onnx",
        ])
        self.assertEqual([row["generation"]["seed"] for row in rows], [2_300_000_000, 3_300_000_000])
        self.assertEqual([row["generation_seed_offset"] for row in rows], [300_000_000, 300_000_000])
        self.assertEqual([row["generation"]["start_position"] for row in rows], ["initial", "initial"])
        self.assertEqual([row["replay_buffer_cycles"] for row in rows], [[1, 2], [1, 2, 3]])
        for row in [*rows, *intervals]:
            self.assertEqual(row["cycles_dir"], "cycles-branch")
            self.assertEqual(row["base_cycles_dir"], "cycles")
            self.assertEqual(row["branch_from"], 1)
        expected_files = [f"{directory}/cycle-{cycle:04d}/selfplay/chunk-{chunk:05d}.mnsd"
                          for cycle, directory in ((1, "cycles"), (2, "cycles-branch"), (3, "cycles-branch"))
                          for chunk in (0, 1)]
        self.assertEqual(rows[1]["training_files"], expected_files)
        self.assertEqual(rows[1]["teacher_stats"]["files"], expected_files[-2:])
        starts = self.remote.starts[before:]
        self.assertEqual([stem for stem, _, _, _ in starts], [
            f"cycles-branch/cycle-{cycle:04d}/{stage}" for cycle in (2, 3)
            for stage in ("selfplay", "train", "check")
        ])
        for cycle, previous in ((2, "cycles/cycle-0001"), (3, "cycles-branch/cycle-0002")):
            command = shlex.split(next(body for stem, body, _, _ in starts
                                      if stem == f"cycles-branch/cycle-{cycle:04d}/train"))
            self.assertEqual(command[command.index("--init") + 1], previous + "/train/checkpoint.pt")
            target = self.root / f"nets/cycles-branch/cycle-{cycle:04d}.onnx"
            self.assertEqual(target.read_bytes(), f"network {cycle}".encode())
            self.assertEqual(target.stat().st_mode & 0o222, 0)
            for stage in ("selfplay/summary.json", "train/summary.json", "check/cpu-b1.compare.json"):
                self.assertTrue((self.root / f"cycles-branch/cycle-{cycle:04d}" / stage).is_file())
        ledger = [json.loads(line) for line in (self.root / "seed-ledger.jsonl").read_text().splitlines()]
        self.assertEqual([(row["name"], row["seed"]) for row in ledger], [
            ("cycle-0001-gen", 1_000_000_000), ("cycle-0002-gen", 2_000_000_000),
            ("cycles-branch-0002-gen", 2_300_000_000), ("cycles-branch-0003-gen", 3_300_000_000),
        ])
        for path, content in unchanged.items():
            self.assertEqual(path.read_bytes(), content, str(path))
        count = len(self.remote.starts)
        self.execute(options)
        self.assertEqual(len(self.remote.starts), count)
        (self.root / "nets/cycles-branch/cycle-0002.onnx").unlink()
        with self.assertRaises(ValueError):
            self.execute(options)
        # 本線の同番号のネットや台帳では、別系列の未確定状態を補完しない。
        (self.root / "cycles-branch.jsonl").write_bytes(b"")
        with self.assertRaises(ValueError):
            self.execute(options)
        self.assertEqual(len(self.remote.starts), count)

    def test_nested_relative_directory_is_used_by_all_stages(self):
        directory = "experiments/branch's-run"
        shutil.copytree(self.root / "cycles", self.root / "base cycles")
        self.execute(replace(self.options, cycles_dir=Path(directory), base_cycles_dir=Path("base cycles")))
        row = json.loads((self.root / f"{directory}.jsonl").read_text())
        self.assertEqual(row["cycle"], 1)
        self.assertEqual(row["generation"]["network"], "base cycles/cycle-0000/model.onnx")
        self.assertTrue((self.root / f"{directory}-sessions.jsonl").is_file())
        self.assertTrue((self.root / f"nets/{directory}/cycle-0001.onnx").is_file())
        self.assertEqual([stem for stem, _, _, _ in self.remote.starts], [
            f"{directory}/cycle-0001/{stage}" for stage in ("selfplay", "train", "check")
        ])

    def test_missing_previous_network_stops_before_generation(self):
        self.saved_generation(self.root)
        write(self.root / "nets/cycle-0001.onnx", b"published network")
        write_json(self.root / "cycles.jsonl", {"cycle": 1})
        path = self.root / "seed-ledger.jsonl"
        seed_registration(path, "cycle-0001-gen", 10**9, 10)
        ledger = path.read_bytes()
        with self.assertRaisesRegex(FileNotFoundError, r"cycle-0001/train/model\.onnx"):
            self.execute(replace(self.options, first_cycle=2, last_cycle=2,
                                 cycle1_reference_summary=None))
        self.assertEqual(self.remote.starts, [])
        self.assertEqual((self.root / "seed-ledger.jsonl").read_bytes(), ledger)

    def test_missing_initial_network_stops_before_generation(self):
        (self.root / "cycles/cycle-0000/model.onnx").unlink()
        with self.assertRaises(FileNotFoundError):
            self.runner.run()
        self.assertEqual(self.remote.starts, [])
        self.assertEqual((self.root / "seed-ledger.jsonl").read_bytes(), b"")

    def test_missing_remote_network_does_not_commit_training_summary(self):
        def complete(stem, body):
            code = self.complete_job(stem, body)
            if stem.endswith("/train"):
                (self.remote_root / stem / "model.onnx").unlink()
            return code

        self.remote.on_start = complete
        with self.assertRaises(FileNotFoundError):
            self.runner.run()
        self.assertFalse((self.root / "cycles/cycle-0001/train/summary.json").exists())
        self.assertEqual((self.root / "cycles/cycle-0001/train/checkpoint.pt").read_bytes(), b"checkpoint 1")
        self.assertTrue((self.root / "cycles/cycle-0001/selfplay/chunk-00000.json").is_file())
        self.assertTrue((self.root / "cycles/cycle-0001/selfplay.err").is_file())
        self.assertFalse((self.root / "cycles/cycle-0001/check.exit").exists())
        self.assertFalse((self.root / "cycles.jsonl").exists())
        self.assertEqual([Path(item[0]).name for item in self.remote.starts], ["selfplay", "train"])

    def test_mismatched_network_hash_does_not_commit_training_summary(self):
        def complete(stem, body):
            code = self.complete_job(stem, body)
            if stem.endswith("/train"):
                path = self.remote_root / stem / "summary.json"
                summary = json.loads(path.read_text())
                summary["network_sha256"] = "f" * 64
                write_json(path, summary)
            return code

        self.remote.on_start = complete
        with self.assertRaises(ValueError):
            self.runner.run()
        self.assertFalse((self.root / "cycles/cycle-0001/train/summary.json").exists())
        self.assertTrue((self.root / "cycles/cycle-0001/train/model.onnx").is_file())
        self.assertTrue((self.root / "cycles/cycle-0001/train.log").is_file())
        self.assertTrue((self.root / "cycles/cycle-0001/train/checkpoint.pt").is_file())
        self.assertFalse((self.root / "cycles/cycle-0001/check.exit").exists())
        self.assertFalse((self.root / "cycles.jsonl").exists())


    def test_comparison_failure_receives_all_outputs_and_blocks_next_cycle(self):
        self.compare_failure = True
        out = "cycles/cycle-0001/check"
        check = self.root / out
        marker = self.root / (out + ".exit")
        sync_replace = runner_module._sync_replace

        def commit(temporary, path):
            if path == marker:
                self.assertEqual((self.root / (out + ".log")).read_bytes(), b"process log\n")
                self.assertEqual({p.name for p in check.iterdir()},
                                 {p.name for p in (self.remote_root / out).iterdir()})
            sync_replace(temporary, path)

        with patch.object(runner_module, "_sync_replace", side_effect=commit), \
                self.assertRaisesRegex(RuntimeError, "network check exited 1"):
            self.execute(replace(self.options, last_cycle=2))
        self.assertEqual(marker.read_text(), "1\n")
        self.assertEqual(len(list(check.glob("*.compare.json"))), 6)
        self.assertEqual(len(list(check.glob("*.compare.exit"))), 6)
        self.assertEqual((check / "cpu-b7.compare.exit").read_text().strip(), "1")
        self.assertTrue((check / "trt-b256.json").is_file())
        self.assertTrue((check / "elapsed-seconds").is_file())
        self.assertFalse((self.root / "nets/cycle-0001.onnx").exists())
        self.assertFalse((self.root / "cycles.jsonl").exists())
        self.assertEqual([Path(item[0]).name for item in self.remote.starts], ["selfplay", "train", "check"])

    def test_balance_increase_is_recorded_without_assuming_credits_or_purchase(self):
        self.remote.balances = [100.0, 110.0]
        self.runner.run()
        interval = json.loads((self.root / "sessions.jsonl").read_text())
        self.assertEqual(interval["balance_difference"], -10)
        self.assertTrue(interval["balance_increased"])
        self.assertNotIn("purchased", interval)
        self.assertNotIn("granted", interval)

    def test_live_generation_is_monitored_without_relaunch(self):
        stem = self.saved_generation(self.remote_root)
        self.remote.states[stem] = ["running", "running", 0]
        late = [f"{stem}/chunk-00001{suffix}" for suffix in (".mnsd", ".json")]
        saved = {name: (self.remote_root / name).read_bytes() for name in late}
        for name in late:
            (self.remote_root / name).unlink()
        wait = self.remote.wait

        def finish_on_second_wait(job, watch, known, seconds):
            if known:
                for name in late:
                    write(self.remote_root / name, saved[name])
            return wait(job, watch, known, seconds)

        with patch.object(self.remote, "wait", side_effect=finish_on_second_wait), \
                patch.object(self.remote, "files", side_effect=AssertionError("monitored generation listed files")):
            result, _ = self.runner.generation(1, stem, "cycles/cycle-0000/model.onnx", 1000000000, 10, 5, 0.0, 1000)
        self.assertEqual(result["games"], 10)
        self.assertEqual(self.remote.starts, [])
        self.assertEqual(self.remote.waits, [(stem, stem, frozenset(), 60),
                                             (stem, stem, frozenset({"chunk-00000.json"}), 60)])
        self.assertEqual([batch for batch, _ in self.remote.download_batches], [
            [stem + "/config.json"],
            [stem + "/chunk-00000.mnsd", stem + "/chunk-00000.json"],
            [*late, stem + ".out", stem + ".err", stem + "/summary.json"],
        ])
        self.assertEqual(self.remote.uploads, [])
        for name, contents in saved.items():
            self.assertEqual((self.root / name).read_bytes(), contents)

    def test_joining_generation_rejects_different_immutable_files(self):
        for name in ("chunk-00000.mnsd", "chunk-00000.json", "config.json"):
            with self.subTest(name=name), tempfile.TemporaryDirectory() as directory:
                local = Path(directory)
                network = "cycles/cycle-0000/model.onnx"
                write(local / network, (self.root / network).read_bytes())
                stem = self.saved_generation(self.remote_root)
                self.saved_generation(local, complete=False)
                self.remote.states[stem] = ["running", 0]
                original = (local / stem / name).read_bytes()
                # Appending whitespace keeps JSON readable and preserves the generation commit.
                write(self.remote_root / stem / name, original + b" ")
                runner = Runner(replace(self.options, root=local), self.remote)
                try:
                    with self.assertRaisesRegex(ValueError, f"immutable file differs: {stem}/{name}"):
                        runner.generation(1, stem, network, 10**9, 10, 5, 0.0, 1000)
                finally:
                    self.remote.trace.close()
                self.assertFalse((local / stem / "summary.json").exists())
                self.assertEqual((local / stem / name).read_bytes(), original)

    def test_failed_generation_keeps_chunks_and_stops_before_training(self):
        complete = self.remote.on_start

        def fail_after_output(stem, body):
            complete(stem, body)
            return 3

        self.remote.on_start = fail_after_output
        with self.assertRaisesRegex(RuntimeError, "generation exited 3"):
            self.runner.run()
        out = "cycles/cycle-0001/selfplay"
        for name in ("config.json", "chunk-00000.mnsd", "chunk-00000.json"):
            self.assertTrue((self.root / out / name).is_file())
        for suffix in (".out", ".err"):
            self.assertEqual((self.root / (out + suffix)).read_bytes(), b"process log\n")
        self.assertFalse((self.root / out / "summary.json").exists())
        self.assertFalse((self.root / "cycles/cycle-0001/train/summary.json").exists())
        self.assertFalse((self.root / "cycles/cycle-0001/check.exit").exists())
        self.assertEqual(len(self.remote.starts), 1)

    def test_checkpoint_is_polled_while_attaching_to_running_training(self):
        self.saved_generation(self.root)
        out = "cycles/cycle-0001/train"
        write(self.remote_root / out / "checkpoint.pt", b"checkpoint in progress")
        self.remote.states[out] = ["running", "running", 0]
        _, files, latest = replay_buffer(self.options, 1, 1000)
        wait = self.remote.wait

        def inspect_progress(*args):
            if self.remote.waits:
                self.assertEqual((self.root / out / "checkpoint.pt").read_bytes(), b"checkpoint in progress")
                self.assertFalse((self.root / out / "summary.json").exists())
                self.saved_training(self.remote_root)
            return wait(*args)

        with patch.object(self.remote, "wait", side_effect=inspect_progress):
            self.runner.training(1, files, latest)
        self.assertEqual((self.root / out / "checkpoint.pt").read_bytes(), b"checkpoint 1")
        self.assertEqual(self.remote.starts, [])
        self.assertEqual(self.remote.uploads, [])
        self.assertEqual((self.root / out / "summary.json").read_bytes(),
                         (self.remote_root / out / "summary.json").read_bytes())
        self.assertEqual(self.remote.waits, [(out, None, frozenset(), 60)] * 2)

    def test_failed_training_without_checkpoint_keeps_log_without_summary(self):
        complete = self.remote.on_start

        def fail_training(stem, body):
            if stem.endswith("/train"):
                write_json(self.remote_root / stem / "summary.json", {"cycle": 1})
                return 9
            return complete(stem, body)

        self.remote.on_start = fail_training
        with self.assertRaisesRegex(RuntimeError, "training exited 9"):
            self.runner.run()
        out = "cycles/cycle-0001/train"
        self.assertEqual((self.root / (out + ".log")).read_bytes(), b"process log\n")
        self.assertTrue((self.root / "cycles/cycle-0001/selfplay/chunk-00000.json").is_file())
        self.assertFalse((self.root / out / "checkpoint.pt").exists())
        self.assertFalse((self.root / out / "summary.json").exists())
        self.assertFalse((self.root / "cycles/cycle-0001/check.exit").exists())
        self.assertEqual([Path(item[0]).name for item in self.remote.starts], ["selfplay", "train"])

    def test_new_machine_resumes_nas_checkpoint_without_repeating_completed_generation(self):
        complete = self.remote.on_start

        def interrupt_training(stem, body):
            if stem.endswith("/train"):
                write(self.remote_root / stem / "checkpoint.pt", b"partial checkpoint")
                write(self.remote_root / (stem + ".log"), b"training failure\n")
                return 9
            return complete(stem, body)

        self.remote.on_start = interrupt_training
        with self.assertRaisesRegex(RuntimeError, "training exited 9"):
            self.runner.run()
        ledger = (self.root / "seed-ledger.jsonl").read_bytes()
        self.assertEqual((self.root / "cycles/cycle-0001/train/checkpoint.pt").read_bytes(), b"partial checkpoint")
        cycle = self.root / "cycles/cycle-0001"
        self.assertEqual((cycle / "train.log").read_bytes(), b"training failure\n")
        self.assertFalse((cycle / "train/summary.json").exists())
        self.assertFalse((cycle / "check.exit").exists())
        shutil.rmtree(self.remote_root)
        self.remote_root.mkdir()
        self.remote = FakeRemote(self.remote_root)
        self.remote.on_start = self.complete_job
        self.clock.now.return_value = NOW + timedelta(hours=2)
        self.execute(self.options)
        self.assertEqual([Path(item[0]).name for item in self.remote.starts], ["train", "check"])
        command = shlex.split(self.remote.starts[0][1])
        self.assertEqual(command[command.index("train"):], ["train", "--resume", "cycles/cycle-0001/train", "--device", "cuda", "--replay-threads", "12", "--lr", "0.01"])
        self.assertIn("cycles/cycle-0001/train/checkpoint.pt", self.remote.uploads)
        self.assertEqual((cycle / "train.log").read_bytes(), b"process log\n")
        self.assertEqual([path.read_bytes() for path in cycle.glob("train-logs-*/train.log")], [b"training failure\n"])
        self.assertEqual((self.root / "seed-ledger.jsonl").read_bytes(), ledger)
        row = json.loads((self.root / "cycles.jsonl").read_text())
        self.assertEqual(row["elapsed_seconds"]["training"], 7200)

    def test_completed_generation_records_its_commit_and_accepts_a_new_trainer(self):
        complete = self.remote.on_start
        self.remote.on_start = lambda stem, body: 9 if stem.endswith("/train") else complete(stem, body)
        with self.assertRaises(RuntimeError):
            self.runner.run()
        config = (self.root / "cycles/cycle-0001/selfplay/config.json").read_bytes()
        shutil.rmtree(self.remote_root)
        self.remote_root.mkdir()
        self.remote = FakeRemote(self.remote_root)
        self.remote.on_start = self.complete_job
        self.execute(replace(self.options, generation_commit="c" * 40, trainer_commit="e" * 40))
        self.assertEqual([Path(stem).name for stem, _, _, _ in self.remote.starts], ["train", "check"])
        self.assertEqual((self.root / "cycles/cycle-0001/selfplay/config.json").read_bytes(), config)
        row = json.loads((self.root / "cycles.jsonl").read_text())
        self.assertEqual(row["generation_commit"], GENERATION_COMMIT)
        self.assertEqual(row["generation"]["generation_commit"], GENERATION_COMMIT)
        self.assertEqual(row["trainer_commit"], "e" * 40)
        command = shlex.split(self.remote.starts[0][1])
        self.assertEqual(command[command.index("--trainer-commit") + 1], "e" * 40)
        batches = [files for files, _ in self.remote.upload_batches if any(name.endswith(".mnsd") for name in files)]
        self.assertEqual(batches, [[*row["training_files"], "cycles/cycle-0001/train-data.json"]])

    def test_new_generation_checks_its_commit_before_accepting_the_summary(self):
        complete = self.remote.on_start

        def different_commit(stem, body):
            code = complete(stem, body)
            path = self.remote_root / stem / "config.json"
            config = json.loads(path.read_text())
            config["generation_commit"] = "c" * 40
            write_json(path, config)
            return code

        self.remote.on_start = different_commit
        with self.assertRaises(ValueError):
            self.runner.run()
        self.assertFalse((self.root / "cycles/cycle-0001/selfplay/summary.json").exists())
        self.assertEqual([Path(stem).name for stem, _, _, _ in self.remote.starts], ["selfplay"])

    def test_new_machine_restores_generation_config_and_committed_chunks(self):
        complete = self.remote.on_start

        def interrupt_generation(stem, body):
            complete(stem, body)
            write(self.remote_root / (stem + ".out"), b"generation output before failure\n")
            write(self.remote_root / (stem + ".err"), b"generation failure\n")
            return 9

        self.remote.on_start = interrupt_generation
        with self.assertRaises(RuntimeError):
            self.runner.run()
        ledger = (self.root / "seed-ledger.jsonl").read_bytes()
        shutil.rmtree(self.remote_root)
        self.remote_root.mkdir()
        self.remote = FakeRemote(self.remote_root)
        self.remote.hardware.update(gpu_count=2)
        self.remote.on_start = self.complete_job
        self.execute(replace(self.options, threads_per_gpu=4, micro_batch_size=64))
        out = "cycles/cycle-0001/selfplay"
        stem, body, _, _ = self.remote.starts[0]
        self.assertEqual(stem, out)
        command = shlex.split(body)
        self.assertEqual(command[command.index("--threads") + 1], "8")
        self.assertEqual(command[command.index("--devices") + 1], "2")
        generation = json.loads((self.root / "cycles.jsonl").read_text())["generation"]
        self.assertEqual(
            {key: generation[key] for key in ("threads", "threads_per_gpu", "devices")},
            {"threads": 6, "threads_per_gpu": 6, "devices": 1},
        )
        restored = [name for name in self.remote.uploads if name.startswith(out + "/")]
        self.assertEqual(restored, [f"{out}/{name}" for name in (
            "config.json", "chunk-00000.mnsd", "chunk-00000.json",
            "chunk-00001.mnsd", "chunk-00001.json",
        )])
        cycle = self.root / "cycles/cycle-0001"
        self.assertEqual((cycle / "selfplay.out").read_bytes(), b"process log\n")
        self.assertEqual((cycle / "selfplay.err").read_bytes(), b"process log\n")
        self.assertEqual([path.read_bytes() for path in cycle.glob("selfplay-logs-*/selfplay.out")],
                         [b"generation output before failure\n"])
        self.assertEqual([path.read_bytes() for path in cycle.glob("selfplay-logs-*/selfplay.err")],
                         [b"generation failure\n"])
        self.assertEqual((self.root / "seed-ledger.jsonl").read_bytes(), ledger)
        self.assertTrue((self.root / "nets/cycle-0001.onnx").exists())

    def test_generation_restart_rejects_invalid_saved_launch_settings_before_starting(self):
        def fail_generation(stem, body):
            self.complete_job(stem, body)
            (self.remote_root / stem / "summary.json").unlink()
            return 9

        self.remote.on_start = fail_generation
        with self.assertRaisesRegex(RuntimeError, "generation exited 9"):
            self.execute(self.options)

        path = self.root / "cycles/cycle-0001/selfplay/launch.json"
        invalid = b'{"threads": 6, "threads_per_gpu": 4, "devices": 2}\n'
        path.write_bytes(invalid)

        shutil.rmtree(self.remote_root)
        self.remote_root.mkdir()
        self.remote = FakeRemote(self.remote_root)
        self.remote.on_start = self.complete_job
        with self.assertRaises(GenerationLaunchSettingsError):
            self.execute(self.options)
        self.assertEqual(self.remote.starts, [])
        self.assertEqual(path.read_bytes(), invalid)

    def test_elapsed_seconds_start_at_launch_after_input_uploads(self):
        upload = self.remote.upload
        complete = self.remote.on_start

        def timed_upload(root, files, timeout):
            upload(root, files, timeout)
            self.clock.now.return_value += timedelta(seconds=10)

        def timed_job(stem, body):
            code = complete(stem, body)
            self.clock.now.return_value += timedelta(seconds=30)
            return code

        self.remote.upload = timed_upload
        self.remote.on_start = timed_job
        self.runner.run()
        row = json.loads((self.root / "cycles.jsonl").read_text())
        self.assertEqual(row["elapsed_seconds"], {"generation": 30, "training": 30, "checking": 30})
        self.assertEqual(row["interval"]["started_at"], NOW.isoformat())
        self.assertGreater(datetime.fromisoformat(row["interval"]["ended_at"]), NOW + timedelta(seconds=90))


class ArgumentTests(RunnerCase):
    def preflight(self, args):
        path = Path(__file__).resolve().parents[4] / "docs/measurements/alphazero-multi-gpu/launch-vast.py"
        script = runpy.run_path(str(path))["VALIDATE_RUNNER"]
        before = self.root_contents()
        with (patch.object(sys, "argv", ["-c", *args]),
              patch.object(subprocess, "Popen", side_effect=AssertionError("preflight spawned a process")),
              patch.object(socket.socket, "connect", side_effect=AssertionError("preflight connected to the network"))):
            try:
                exec(compile(script, "<runner-preflight>", "exec"), {})
            finally:
                self.assertEqual(self.root_contents(), before)

    def test_vast_launcher_preflight_does_not_run_external_commands_or_write(self):
        self.preflight(self.vast_arguments())

    def test_vast_launcher_preflight_rejects_parser_errors_and_invalid_options(self):
        args = self.vast_arguments()
        invalid_options = args.copy()
        invalid_options[invalid_options.index("--batch-size") + 1] = "0"
        for invalid, reason in (
            (args + ["--unknown"], "--unknown"), (invalid_options, "batch_size"),
            (args + ["--help"], "must describe a run"),
        ):
            with (self.subTest(arguments=invalid), redirect_stdout(io.StringIO()),
                  self.assertRaisesRegex(ValueError, reason)):
                self.preflight(invalid)

    def vast_arguments(self):
        args = self.arguments()
        args[args.index("--machine") + 1] = "vast"
        for flag in ("--session", "--colab-config", "--cycle-cu"):
            index = args.index(flag)
            del args[index:index + 2]
        return [*args, "--vast-instance", "12345"]

    def test_vast_arguments_require_instance_deadline_duration_and_threads_per_gpu(self):
        args = self.vast_arguments()
        before = self.root_contents()
        self.clock.now.return_value = datetime(2026, 10, 29, 3, 0, tzinfo=UTC)
        with patch("minase_zero.__main__.Remote", return_value=self.remote):
            result = invoke_main(main, args)
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertEqual((self.remote.kind, self.remote.vast_instance), ("vast", 12345))
        self.assertIn("deadline does not allow another cycle", result.stderr)
        self.assertEqual(self.root_contents(), before)
        for flag in ("--machine", "--vast-instance", "--deadline", "--cycle-minutes", "--threads-per-gpu"):
            index = args.index(flag)
            with self.subTest(missing=flag):
                self.assert_run_rejected(args[:index] + args[index + 2:], flag)

    def test_invalid_machine_argument_combinations_fail_before_external_commands(self):
        colab = self.arguments()
        vast = self.vast_arguments()
        cases = [colab + ["--vast-instance", "12345"], vast + ["--cycle-cu", "2"],
                 vast + ["--session", "test"], vast + ["--colab-config", "/tmp/c.json"],
                 colab + ["--threads", "4"]]
        for base, flag in ((vast, "--vast-instance"), (colab, "--cycle-cu"),
                           (colab, "--session"), (colab, "--colab-config")):
            index = base.index(flag)
            cases.append(base[:index] + base[index + 2:])
        for base, flag, value in ((vast, "--vast-instance", "0"), (vast, "--vast-instance", "-1"),
                                  (vast, "--vast-instance", "1.5"), (colab, "--threads-per-gpu", "0"),
                                  (colab, "--threads-per-gpu", "-1"), (colab, "--threads-per-gpu", "1.5"),
                                  (colab, "--machine", "unknown")):
            changed = list(base)
            changed[changed.index(flag) + 1] = value
            cases.append(changed)
        for args in cases:
            with self.subTest(args=args), patch("sys.argv", ["minase_zero", *args]), \
                    patch("sys.stderr", new_callable=io.StringIO), \
                    patch("minase_zero.runner.subprocess.run") as run, \
                    patch("minase_zero.runner.load_vast_common") as common:
                self.assertEqual(main(), 1)
                run.assert_not_called()
                common.assert_not_called()

    def test_start_position_and_seed_offset_reject_invalid_options_and_cli_values(self):
        for offset in (-1, 1_000_000_000, 1.5, True, "0"):
            with self.subTest(offset=offset), self.assertRaises(ValueError):
                replace(self.options, generation_seed_offset=offset)
        for offset in (0, 500_000_000, 999_999_999):
            self.assertEqual(replace(self.options, generation_seed_offset=offset).generation_seed_offset, offset)
        with self.assertRaises(ValueError):
            replace(self.options, start_position="unknown")
        for option, value in (("--start-position", "unknown"), ("--generation-seed-offset", "-1"),
                              ("--generation-seed-offset", "1000000000"), ("--generation-seed-offset", "1.5")):
            arguments = self.arguments()
            arguments[arguments.index(option) + 1] = value
            with self.subTest(option=option, value=value):
                self.assert_run_rejected(arguments, "start-position" if option == "--start-position"
                                         else "generation_seed_offset" if value != "1.5" else option)

    def test_cp_per_logit_rejects_nonpositive_and_nonfinite_values(self):
        for value in ("0", "-1", "nan", "inf"):
            args = self.arguments()
            args[args.index("--nn-cp-per-logit") + 1] = value
            with self.subTest(value=value):
                self.assert_run_rejected(args, "nn_cp_per_logit must be finite and positive")

    def test_colab_arguments_other_than_reference_are_required(self):
        args = self.arguments()
        before = self.root_contents()
        exact_start = datetime(2026, 10, 29, 2, 20, tzinfo=UTC)
        self.remote.balances = [0.5]
        with patch("minase_zero.__main__.Remote", return_value=self.remote):
            self.clock.now.return_value = exact_start + timedelta(microseconds=1)
            result = invoke_main(main, args)
            self.assertEqual(result.returncode, 0, result.stderr)
            self.assertIn("deadline does not allow another cycle", result.stderr)
            self.assertEqual(self.remote.balances, [0.5])
            self.clock.now.return_value = exact_start
            result = invoke_main(main, args)
            self.assertEqual(result.returncode, 0, result.stderr)
            self.assertEqual(self.remote.balances, [])
        self.assertEqual(self.root_contents(), before)
        for index in range(1, len(args) - 2, 2):
            with self.subTest(missing=args[index]):
                self.assert_run_rejected(args[:index] + args[index + 2:], args[index])

    def root_contents(self):
        return {path: path.read_bytes() for path in self.root.rglob("*") if path.is_file()}

    def assert_run_rejected(self, args, reason):
        before = self.root_contents()
        with (patch.object(subprocess, "Popen", side_effect=AssertionError("invalid arguments spawned a process")),
              patch.object(socket.socket, "connect", side_effect=AssertionError("invalid arguments connected"))):
            result = invoke_main(main, args)
        assert_cli_error(self, result, reason)
        self.assertEqual(len(result.stderr.splitlines()), 1, result.stderr)
        self.assertEqual(self.root_contents(), before)

    def test_reference_is_required_exactly_for_first_cycle_one(self):
        with self.assertRaises(ValueError):
            replace(self.options, cycle1_reference_summary=None)
        with self.assertRaises(ValueError):
            replace(self.options, first_cycle=2, last_cycle=3)
        result = replace(self.options, first_cycle=2, last_cycle=3, cycle1_reference_summary=None)
        self.assertIsNone(result.cycle1_reference_summary)

    def test_replay_buffer_games_must_be_positive_integer(self):
        for games in (-1, 0, True, 1.5):
            with self.subTest(games=games), self.assertRaises(ValueError):
                replace(self.options, replay_buffer_games=games)
        self.assertEqual(replace(self.options, replay_buffer_games=1).replay_buffer_games, 1)

    def test_invalid_inputs_fail_before_remote_work(self):
        for changes in ({"deadline": NOW.replace(tzinfo=None)}, {"generation_commit": "abcd"},
                        {"trainer_commit": "abcd"}, {"session": "x; echo secret"},
                        {"poll_seconds": 0}, {"cycle_cu": float("nan")}, {"cycle_minutes": -1},
                        {"weight_decay": -1}, {"value_lambda": 2}, {"train_seed_base": 2**64 - 1},
                        {"cycles_dir": Path("/absolute")},
                        {"cycles_dir": Path("cycles branch")},
                        {"base_cycles_dir": Path("../outside")}, {"cycles_dir": Path(".")},
                        {"branch_from": -1}, {"branch_from": 1}, {"branch_from": True}):
            with self.subTest(changes=changes), self.assertRaises(ValueError):
                replace(self.options, **changes)


if __name__ == "__main__":
    unittest.main()
