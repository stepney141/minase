#!/usr/bin/env python3
"""benchの準備命令と、ネット全体のSHA-256によるキャッシュの区別を検証する。"""

from contextlib import redirect_stderr, redirect_stdout
import hashlib
import io
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest
from unittest.mock import patch

import bench_compare as bench
from bench_usi import run_usi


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

    def comparison_args(self, root, cpu_args):
        network = root / "network.bin"
        network.write_bytes(b"weights")
        return [
            "bench_compare.py", "--reference", "reference", "--baseline", "baseline",
            "--parent", "parent", "--eval-file", str(network), "--rounds", "1",
            "--repetitions", "3", "--json", str(root / "report.json"), *cpu_args,
        ]

    def comparison(self, root, cpu_args, speed_nps):
        arguments = self.comparison_args(root, cpu_args)
        cargo = []
        searches = []

        def run(cmd, **kwargs):
            args = cmd[3:] if cmd[0] == "taskset" else cmd
            if args == ["git", "rev-parse", "--show-toplevel"]:
                output = str(root)
            elif args[:3] == ["git", "rev-parse", "--verify"]:
                output = args[3].removesuffix("^{commit}")
            elif args[0] in ("git", "tar"):
                output = b""
            elif args[0] == "cargo":
                self.assertEqual(args[:2], ["cargo", "build"])
                self.assertIn("--release", args)
                self.assertIn(("--bin", "minase"), list(zip(args, args[1:])))
                cargo.append((cmd, kwargs["cwd"]))
                output = b""
            else:
                binary = Path(args[0])
                label = "candidate" if binary == root / "target/release/minase" else binary.parents[3].name
                bench_line, = [line for line in kwargs["input"].splitlines() if line.startswith("bench ")]
                repetitions = int(bench_line.split()[-1])
                searches.append((label, repetitions, tuple(cmd)))
                output = OUTPUT.replace("nps=100", f"nps={speed_nps[label]}") if repetitions == 3 else OUTPUT
            return subprocess.CompletedProcess(cmd, 0, stdout=output)

        with patch.object(sys, "argv", arguments), patch("subprocess.run", side_effect=run):
            result = bench.main()
        return result, cargo, searches, json.loads((root / "report.json").read_text())

    def test_cpu_option_pins_searches_but_not_builds(self):
        # bench_compareのCPU固定は局面照合と速度測定に適用し、ビルドには適用しない。
        speed_nps = {"baseline": 101, "reference": 202, "parent": 303, "candidate": 404}
        for cpu_args, prefix in (([], []), (["--cpu", "6"], ["taskset", "-c", "6"])):
            with self.subTest(cpu_args=cpu_args), tempfile.TemporaryDirectory() as name, redirect_stdout(io.StringIO()):
                root = Path(name)
                result, cargo, searches, report = self.comparison(root, cpu_args, speed_nps)
                self.assertEqual(result, 0)
                roots = {label: root / "target" / "bench-cache" / label / "src"
                         for label in ("baseline", "reference", "parent")}
                roots["candidate"] = root
                self.assertEqual({cwd for _, cwd in cargo}, set(roots.values()))
                self.assertEqual({cmd[0] for cmd, _ in cargo}, {"cargo"})
                self.assertEqual(set(searches), {
                    (label, sample_size, (*prefix, str(roots[label] / "target/release/minase"), "--protocol", "usi"))
                    for sample_size, labels in ((1, ("reference", "candidate")), (3, tuple(speed_nps)))
                    for label in labels
                })
                self.assertEqual(
                    {label: [sample["nps"] for sample in samples]
                     for label, samples in report["rounds_by_label"].items()},
                    {label: [nps] for label, nps in speed_nps.items()},
                )

    def test_negative_cpu_is_rejected_as_invalid_argument(self):
        with tempfile.TemporaryDirectory() as name, redirect_stderr(io.StringIO()) as stderr:
            arguments = self.comparison_args(Path(name), ["--cpu", "-1"])
            with (
                patch.object(sys, "argv", arguments),
                patch("subprocess.run", side_effect=lambda *args, **kwargs: self.fail(f"unexpected command: {args}")),
                self.assertRaises(SystemExit) as error,
            ):
                bench.main()
            self.assertEqual(error.exception.code, 2)
            diagnostic = stderr.getvalue().splitlines()[-1:]
            self.assertEqual(len(diagnostic), 1, stderr.getvalue())
            self.assertIn(": error:", diagnostic[0])
            self.assertIn("--cpu", diagnostic[0])

    def test_run_usi_launches_child_with_requested_affinity(self):
        with tempfile.TemporaryDirectory() as name:
            root = Path(name)
            engine = root / "engine"
            engine.write_text(
                f"#!{sys.executable}\n"
                "import json, os, sys\n"
                "print(json.dumps([os.environ.get('TEST_CPU'), sys.argv[1:], sys.stdin.read()]))\n"
            )
            engine.chmod(0o755)
            taskset = root / "taskset"
            taskset.write_text(
                f"#!{sys.executable}\n"
                "import os, sys\n"
                "flag, cpu, engine, *args = sys.argv[1:]\n"
                "os.environ['TEST_CPU'] = cpu if flag == '-c' else flag\n"
                "os.execv(engine, [engine, *args])\n"
            )
            taskset.chmod(0o755)
            with patch.dict(os.environ, {"PATH": str(root), "TEST_CPU": ""}):
                for cpu, observed in ((None, ""), (4, "4")):
                    with self.subTest(cpu=cpu):
                        output = run_usi(engine, ["isready"], cpu=cpu)
                        self.assertEqual(json.loads(output), [observed, ["--protocol", "usi"], "isready\nquit\n"])

    def test_run_usi_rejects_negative_cpu_before_launch(self):
        with (
            patch("subprocess.run", side_effect=lambda *args, **kwargs: self.fail(f"unexpected command: {args}")),
            self.assertRaises(ValueError),
        ):
            run_usi(Path("engine"), [], cpu=-1)


if __name__ == "__main__":
    unittest.main()
