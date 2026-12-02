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

            def measure(binary, depth, threads, repetitions, eval_file):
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


if __name__ == "__main__":
    unittest.main()
