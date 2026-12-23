#!/usr/bin/env python3
"""benchの準備命令と、ネット全体のSHA-256によるキャッシュの区別を検証する。"""

from contextlib import redirect_stdout
import hashlib
import io
import json
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest
from unittest.mock import patch

import bench_compare as bench


OUTPUT = ("info string position=start depth=5 nodes=100 best=7g7f score=10 elapsed=1.0s\n"
          "info string median: depth=5 nodes=100 elapsed=1.0s nps=100\n"
          "info string end\n")


class BenchTests(unittest.TestCase):
    def test_bench_prepares_rules_and_network_before_search(self):
        with tempfile.TemporaryDirectory() as name:
            engine = Path(name) / "engine"
            status = engine.with_suffix(".status")
            engine.write_text(
                f"#!{sys.executable}\n"
                "import sys\nfrom pathlib import Path\n"
                "assert sys.argv[1:] == ['--protocol', 'usi']\n"
                "assert sys.stdin.read() == "
                "'setoption name RuleSet value JCSA\\n"
                "setoption name EvalFile value /net file.bin\\nisready\\n"
                "bench depth 5 threads 2 repetitions 3\\nquit\\n'\n"
                f"print({OUTPUT!r}, end='')\n"
                "sys.exit(int(Path(__file__).with_suffix('.status').read_text()))\n"
            )
            engine.chmod(0o755)
            status.write_text("0")
            args = (engine, 5, 2, 3, Path("/net file.bin"))
            self.assertEqual(bench.run_bench(*args), OUTPUT)
            status.write_text("7")
            with self.assertRaises(subprocess.CalledProcessError) as error:
                bench.run_bench(*args)
            self.assertEqual(error.exception.returncode, 7)

    def test_reference_cache_changes_when_only_network_header_changes(self):
        with tempfile.TemporaryDirectory() as name:
            root = Path(name)
            network = root / "network.bin"
            report = root / "report.json"
            for commit in ("reference", "baseline", "parent"):
                (root / commit).mkdir()
            arguments = ["bench_compare.py", "--reference", "reference", "--baseline", "baseline",
                         "--parent", "parent", "--eval-file", str(network), "--rounds", "1", "--threads", "2",
                         "--json", str(report)]

            def measure(binary, depth, threads, repetitions, eval_file, *, cpu=None):
                self.assertEqual(eval_file, network)
                if repetitions != 1:
                    # Speed sampling should not be consulted for position comparisons.
                    return OUTPUT[OUTPUT.index("info string median:"):]
                if binary == root / "reference/target/release/minase":
                    return OUTPUT.replace("score=10", f"score={reference_score}")
                return OUTPUT

            with (patch.object(sys, "argv", arguments),
                  patch.object(bench, "run", return_value=str(root)),
                  patch.object(bench, "resolve_commit", side_effect=lambda root, spec: spec),
                  patch.object(bench, "build_commit", side_effect=lambda root, commit: root / commit / "target/release/minase"),
                  patch.object(bench, "build_worktree", return_value=root / "target/release/minase"),
                  patch.object(bench, "run_bench", side_effect=measure),
                  redirect_stdout(io.StringIO())):
                digests = []
                for content, reference_score, expected_score in (
                    (b"header A\x00weights", 10, 10),
                    (b"header A\x00weights", 23, 10),
                    (b"header B\x00weights", 31, 31),
                ):
                    with self.subTest(content=content, incoming_score=reference_score):
                        network.write_bytes(content)
                        expected = [] if expected_score == 10 else [
                            {"position": "start", "field": "score",
                             "reference": expected_score, "candidate": 10},
                        ]
                        self.assertEqual(bench.main(), int(bool(expected)))
                        self.assertEqual(json.loads(report.read_text())["mismatches"], expected)
                        digests.append(hashlib.sha256(content).hexdigest())
                self.assertEqual({path.name for path in (root / "reference").glob("*.txt")},
                                 {f"bench-depth5-threads2-{digest}.txt" for digest in digests})

    def test_cpu_pinning_wraps_only_search_launch_with_taskset_and_rejects_negative_cpu(self):
        with tempfile.TemporaryDirectory() as name:
            root = Path(name)
            engine = root / "engine"
            engine.write_text(f"#!{sys.executable}\nprint({OUTPUT!r}, end='')\n")
            engine.chmod(0o755)
            observed_commands: list[list[str]] = []

            def fake_run(cmd, **kwargs):
                observed_commands.append(list(cmd))
                return subprocess.CompletedProcess(cmd, 0, stdout=OUTPUT, stderr="")

            with patch("bench_usi.subprocess.run", side_effect=fake_run):
                bench.run_bench(engine, 5, 1, 3, Path("/net.bin"))
                bench.run_bench(engine, 5, 1, 3, Path("/net.bin"), cpu=4)

            self.assertEqual(observed_commands[0], [str(engine), "--protocol", "usi"])
            self.assertEqual(observed_commands[1], ["taskset", "-c", "4", str(engine), "--protocol", "usi"])

            network = root / "network.bin"
            network.write_bytes(b"weights")
            for commit in ("reference", "baseline", "parent"):
                (root / commit).mkdir()
            build_calls: list[str] = []
            bench_cpus: list[int | None] = []

            def record_build_commit(_root, commit):
                build_calls.append(f"commit:{commit}")
                return root / commit / "target/release/minase"

            def record_build_worktree(_root):
                build_calls.append("worktree")
                return root / "target/release/minase"

            def record_run_bench(binary, depth, threads, repetitions, eval_file, *, cpu=None):
                bench_cpus.append(cpu)
                return OUTPUT

            arguments = [
                "bench_compare.py",
                "--reference",
                "reference",
                "--baseline",
                "baseline",
                "--parent",
                "parent",
                "--eval-file",
                str(network),
                "--rounds",
                "1",
                "--cpu",
                "6",
            ]
            with (
                patch.object(sys, "argv", arguments),
                patch.object(bench, "run", return_value=str(root)),
                patch.object(bench, "resolve_commit", side_effect=lambda _r, spec: spec),
                patch.object(bench, "build_commit", side_effect=record_build_commit),
                patch.object(bench, "build_worktree", side_effect=record_build_worktree),
                patch.object(bench, "run_bench", side_effect=record_run_bench),
                redirect_stdout(io.StringIO()),
            ):
                self.assertEqual(bench.main(), 0)
            self.assertEqual(len(build_calls), 4)
            self.assertTrue(bench_cpus and all(c == 6 for c in bench_cpus))

            with patch("bench_compare.subprocess.run") as cargo_run:
                cargo_run.return_value = subprocess.CompletedProcess([], 0, stdout=b"", stderr=b"")
                bench.build_worktree(root)
            self.assertEqual(
                cargo_run.call_args_list[0].args[0],
                ["cargo", "build", "--release", "--bin", "minase"],
            )

            bad_args = [*arguments[:-1], "-1"]
            with (
                patch.object(sys, "argv", bad_args),
                redirect_stdout(io.StringIO()),
            ):
                with self.assertRaises(SystemExit) as bad_exit:
                    bench.main()
                self.assertNotEqual(bad_exit.exception.code, 0)


if __name__ == "__main__":
    unittest.main()
