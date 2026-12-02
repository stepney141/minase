"""学習CLIの引数と、子孫を強制終了・時間切れ・中断時に残さないことを確かめる。"""

import json
import os
from pathlib import Path
import select
import signal
import subprocess
import sys
import tempfile
import unittest
from unittest.mock import patch

from minase_zero.__main__ import main
from tests.cli import (assert_cli_error, init_arguments, invoke_main, isolated_cpu_fabric, kill_training,
                       require_success, run_cli, run_command, set_training_data, train_arguments)
from tests.test_data import single_game, write_small


WORKER = """
import signal, subprocess, sys
child = subprocess.Popen([sys.executable, '-c', 'import signal; signal.pause()'], start_new_session=True)
print(child.pid, flush=True)
signal.pause()
"""

LAUNCHER = """
import json, signal, subprocess, sys
workers = [subprocess.Popen([sys.executable, '-c', sys.argv[1]], stdout=subprocess.PIPE,
                            text=True, start_new_session=True) for _ in range(2)]
print(json.dumps([worker.pid for worker in workers] +
                 [int(worker.stdout.readline()) for worker in workers]), flush=True)
signal.pause()
"""


class SamplesArgumentTests(unittest.TestCase):
    def setUp(self):
        directory = tempfile.TemporaryDirectory()
        self.addCleanup(directory.cleanup)
        self.root = Path(directory.name)
        self.arguments = train_arguments(self.root / "initial.pt", self.root / "train")

    def test_samples_accepts_latest_or_positive_integer(self):
        initial = self.root / "initial"
        require_success(run_cli(init_arguments(initial, 23)))
        data = self.root / "samples.mnsd"
        # For seed 20261038, game 1 is validation and 7/14 are training diagnostics.
        write_small(data, [single_game(game, 0, 0, 123, (65535,)) for game in (1, 7, 14)], "lishogi")

        def arguments(value, output):
            args = train_arguments(initial / "checkpoint.pt", output)
            set_training_data(args, [str(data)])
            for flag, argument in (("--latest-data", str(data)), ("--batch-size", "1"),
                                   ("--micro-batch-size", "1"), ("--samples", value)):
                args[args.index(flag) + 1] = argument
            return args

        for value, recorded, count in (("latest", "latest", 2), ("1", 1, 1)):
            with self.subTest(value=value):
                output = self.root / f"samples-{value}"
                require_success(run_cli(arguments(value, output)))
                summary = json.loads((output / "summary.json").read_text())
                self.assertEqual((summary["config"]["samples"], summary["positions_seen"]), (recorded, count))

        # A large positive integer is parsed without truncation, then rejected
        # by the size of the real replay data rather than by argument parsing.
        output = self.root / "oversized"
        args = arguments("90429193", output)
        with isolated_cpu_fabric():
            assert_cli_error(self, invoke_main(main, args),
                             "sample count 90429193 must not exceed replay buffer training count 2")
        self.assertFalse((output / "checkpoint.pt").exists())

    def test_samples_is_required_and_rejects_invalid_values(self):
        for value in (None, "0", "-1", "1.5", "all", "", "LATEST"):
            with self.subTest(value=value):
                args = self.arguments.copy()
                index = args.index("--samples")
                if value is None:
                    del args[index:index + 2]
                else:
                    args[index + 1] = value
                assert_cli_error(self, invoke_main(main, args), "--samples")
                self.assertFalse((self.root / "train").exists())

    def test_resume_rejects_samples(self):
        output = self.root / "train"
        arguments = ["train", "--resume", str(output), "--device", "cpu", "--replay-threads", "1", "--lr", "0.01"]
        for value in ("latest", "100"):
            with self.subTest(value=value):
                assert_cli_error(self, invoke_main(main, [*arguments, "--samples", value]),
                                 "unrecognized arguments: --samples")
                self.assertFalse(output.exists())


class CliProcessTests(unittest.TestCase):
    def ready_pids(self, process):
        ready, _, _ = select.select([process.stdout], [], [], 10)
        self.assertTrue(ready, "worker processes did not start")
        return [process.pid, *json.loads(process.stdout.readline())]

    @staticmethod
    def stop_groups(pids):
        for pid in pids:
            try:
                os.killpg(pid, signal.SIGKILL)
            except ProcessLookupError:
                pass

    def assert_stopped(self, pids):
        for pid in pids:
            with self.subTest(pid=pid):
                try:
                    status = Path(f"/proc/{pid}/stat").read_text().rsplit(")", 1)[1].split()[0]
                except (FileNotFoundError, ProcessLookupError):
                    continue
                self.assertIn(status, ("Z", "X"), f"process {pid} survived")

    def test_sigkill_stops_workers_and_grandchildren_in_separate_sessions(self):
        with subprocess.Popen([sys.executable, "-c", LAUNCHER, WORKER], stdout=subprocess.PIPE,
                              text=True, start_new_session=True) as process:
            pids = [process.pid]
            try:
                pids = self.ready_pids(process)
                self.assertEqual(len(pids), 5)
                self.assertEqual(kill_training(process), -signal.SIGKILL)
                self.assert_stopped(pids)
            finally:
                self.stop_groups(pids)
                process.wait(timeout=10)

    def test_run_command_cleans_up_workers_on_timeout_and_interruption(self):
        for error in (subprocess.TimeoutExpired("training", 180), KeyboardInterrupt()):
            pids = []

            def interrupted(process, timeout):
                pids.extend(self.ready_pids(process))
                raise error

            with self.subTest(error=type(error).__name__):
                try:
                    with patch.object(subprocess.Popen, "communicate", new=interrupted):
                        with self.assertRaises(type(error)) as caught:
                            run_command([sys.executable, "-c", LAUNCHER, WORKER])
                    self.assertIs(caught.exception, error)
                    self.assertEqual(len(pids), 5)
                    self.assert_stopped(pids)
                finally:
                    self.stop_groups(pids)
