"""仕様の計算式と偽の生成器を使い、生成の測定と記録の保全を確かめる。"""

from contextlib import redirect_stderr, redirect_stdout
from datetime import datetime, timezone
import importlib.util
import io
import json
import os
from pathlib import Path
import sys
import tempfile
import unittest
from unittest.mock import patch


SCRIPT = Path(__file__).with_name("measure-generation.py")
spec = importlib.util.spec_from_file_location("measure_generation", SCRIPT)
measure = importlib.util.module_from_spec(spec)
spec.loader.exec_module(measure)

COMMIT = "0123456789abcdef" * 2 + "01234567"
CHECKSUM = "a" * 64
FAKE_GENERATOR = '''
import json
import os
from pathlib import Path
import resource
import sys

scenario = json.loads(Path(__file__).with_name("generator.json").read_text())
arguments = sys.argv[1:]
output = Path(arguments[arguments.index("--output-dir") + 1])
with Path(__file__).with_name("argv.jsonl").open("a") as launches:
    launches.write(json.dumps(arguments) + "\\n")
(output / "arguments.json").write_text(json.dumps(arguments))
(output / "environment.json").write_text(json.dumps({
    name: os.environ[name] for name in ("ORT_DYLIB_PATH", "XDG_CACHE_HOME") if name in os.environ
}))
if scenario["summary"] is not None:
    (output / "summary.json").write_text(json.dumps(scenario["summary"]))
(output / "chunk-00000.json").write_text("{}")
(output / "chunk-00000.mnsd").write_bytes(b"games")
(output / "chunk-00000.resigned.mnsd").write_bytes(b"resigned games")
if scenario.get("block_record"):
    (output.parent.parent / "runs.jsonl").mkdir()
for line in scenario["stdout"]:
    print(line)
for line in scenario["stderr"]:
    print(line, file=sys.stderr)
if scenario["exit_code"] < 0:
    sys.stdout.flush()
    sys.stderr.flush()
    resource.setrlimit(resource.RLIMIT_CORE, (0, 0))
    os.kill(os.getpid(), -scenario["exit_code"])
raise SystemExit(scenario["exit_code"])
'''


class MeasurementTests(unittest.TestCase):
    def setUp(self) -> None:
        temporary = tempfile.TemporaryDirectory(prefix="measure-generation-test-")
        self.addCleanup(temporary.cleanup)
        self.root = Path(temporary.name)
        self.out = self.root / "measurements"
        self.network = self.root / "network with spaces.onnx"
        self.network.write_bytes(b"test network")
        self.minase = self.root / "fake minase"
        self.minase.write_text(f"#!{sys.executable}\n{FAKE_GENERATOR}", encoding="utf-8")
        self.minase.chmod(0o755)
        self.variants_path = self.root / "variants.json"
        self.variants = [self.variant("S", None), self.variant("A", "S")]
        self.write_variants(self.variants)
        self.scenario = {
            "summary": {"positions": 30, "resigned_positions": 10, "plies": 70,
                        "full_searches": 44, "fast_searches": 26, "games": 8,
                        "discarded_max_ply": 1, "training_positions": 999},
            "stdout": [f"network_sha256: {CHECKSUM}", "elapsed_seconds: 2.500000",
                       "positions_per_second: 999.000000"],
            "stderr": ["generator diagnostic"],
            "exit_code": 0,
        }
        self.write_scenario()

    def variant(self, name: str, parent: str | None) -> dict:
        return {"name": name, "minase": str(self.minase), "network": str(self.network),
                "commit": COMMIT, "parent": parent}

    def write_variants(self, value: object) -> None:
        self.variants_path.write_text(json.dumps(value), encoding="utf-8")

    def write_scenario(self) -> None:
        (self.root / "generator.json").write_text(json.dumps(self.scenario), encoding="utf-8")

    def run_arguments(self) -> list[str]:
        return ["run", "--variants", str(self.variants_path), "--out", str(self.out),
                "--round-start", "0", "--rounds", "1", "--games", "8", "--chunk-games", "4",
                "--devices", "2", "--threads-per-gpu", "3", "--games-per-thread", "128",
                "--simulations", "32", "--seed", "17"]

    def warm_arguments(self) -> list[str]:
        return ["warm", "--variants", str(self.variants_path), "--out", str(self.out),
                "--devices", "2", "--threads-per-gpu", "3", "--games-per-thread", "128",
                "--simulations", "32", "--seed", "17"]

    def invoke(self, arguments: list[str]) -> tuple[int, str, str]:
        stdout, stderr = io.StringIO(), io.StringIO()
        with redirect_stdout(stdout), redirect_stderr(stderr):
            code = measure.main(arguments)
        return code, stdout.getvalue(), stderr.getvalue()

    def read_rows(self, path: Path) -> list[dict]:
        return [json.loads(line) for line in path.read_text(encoding="utf-8").splitlines()]

    def write_rows(self, path: Path, rows: list[dict]) -> None:
        path.write_text("".join(json.dumps(row) + "\n" for row in rows), encoding="utf-8")

    def write_speeds(self, samples: dict[str, list[float]]) -> list[Path]:
        # 2ファイルに分け、全ファイルを合わせた中央値になることも検査する。
        files = [self.root / "first.jsonl", self.root / "second.jsonl"]
        lines = [[], []]
        for name, speeds in samples.items():
            for number, speed in enumerate(speeds):
                lines[number % 2].append({"round": number, "name": name, "commit": COMMIT,
                                          "positions_per_second": speed, "exit_code": 0})
        for path, rows in zip(files, lines):
            self.write_rows(path, rows)
        return files

    def test_run_records_counts_arguments_environment_and_deletes_only_games(self) -> None:
        started = datetime(2026, 11, 13, 10, 25, 20, tzinfo=timezone.utc)
        environment = {"ORT_DYLIB_PATH": "/caller/runtime.so", "XDG_CACHE_HOME": "/caller/cache"}
        with patch.dict(os.environ, environment), patch.object(measure, "datetime") as clock:
            clock.now.side_effect = lambda tz=None: started.astimezone(tz) if tz else started.replace(tzinfo=None)
            code, stdout, stderr = self.invoke(self.run_arguments())
        self.assertEqual((code, stdout, stderr), (0, "", ""))
        rows = self.read_rows(self.out / "runs.jsonl")
        self.assertEqual(len(rows), 2)
        for position, name in enumerate(("S", "A")):
            output = self.out / "round-00" / name
            row = rows[position].copy()
            started_at = datetime.fromisoformat(row.pop("started_at"))
            self.assertEqual(started_at.utcoffset().total_seconds(), 0)
            self.assertEqual(started_at, started)
            self.assertEqual(row, {
                "round": 0, "position": position, "name": name, "commit": COMMIT,
                "network_sha256": CHECKSUM, "training_positions": 40, "plies": 70,
                "full_searches": 44, "fast_searches": 26, "games": 8, "discarded_max_ply": 1,
                "elapsed_seconds": 2.5, "positions_per_second": 16.0, "exit_code": 0,
            })
            self.assertIs(type(row["exit_code"]), int)
            arguments = json.loads((output / "arguments.json").read_text())
            self.assertEqual(arguments[:2], ["data", "zero-selfplay"])
            self.assertEqual(dict(zip(arguments[2::2], arguments[3::2])), {
                "--output-dir": str(output), "--nn-model": str(self.network),
                "--nn-backend": "tensorrt", "--generation-commit": COMMIT, "--seed": "17",
                "--start-position": "shuffled-setup", "--games": "8",
                "--target-positions": "1000000000", "--chunk-games": "4", "--simulations": "32",
                "--playthrough-percent": "100", "--threads": "6", "--devices": "2",
                "--games-per-thread": "128",
            })
            self.assertEqual(json.loads((output / "environment.json").read_text()), environment)
            self.assertEqual(list(output.glob("*.mnsd")), [])
            self.assertTrue((output / "summary.json").is_file())
            self.assertTrue((output / "chunk-00000.json").is_file())
            log = (output.parent / f"{name}.log").read_text()
            self.assertIn("generator diagnostic", log)
            self.assertIn(f"network_sha256: {CHECKSUM}", log)

    def test_round_parity_uses_absolute_round_numbers(self) -> None:
        previous = self.out / "round-04" / "S"
        previous.mkdir(parents=True)
        sentinel = previous / "summary.json"
        sentinel.write_bytes(b"previous output")
        record = self.out / "runs.jsonl"
        self.write_rows(record, [{"round": 4, "name": "S"}, {"round": 4, "name": "A"}])
        existing = record.read_bytes()
        arguments = self.run_arguments()
        arguments[arguments.index("--round-start") + 1] = "5"
        arguments[arguments.index("--rounds") + 1] = "2"

        def prepared_report(_args, _variant, output, _games, _chunks):
            output.mkdir(parents=True)
            (output / "summary.json").write_text(json.dumps(self.scenario["summary"]), encoding="utf-8")
            return 0, "\n".join(self.scenario["stdout"])

        with patch.object(measure, "_generate", side_effect=prepared_report):
            code, _, stderr = self.invoke(arguments)
        self.assertEqual(code, 0, stderr)
        self.assertTrue(record.read_bytes().startswith(existing))
        rows = self.read_rows(record)
        self.assertEqual(rows[:2], [{"round": 4, "name": "S"}, {"round": 4, "name": "A"}])
        self.assertEqual([(row["round"], row["position"], row["name"]) for row in rows[2:]], [
            (5, 0, "A"), (5, 1, "S"), (6, 0, "S"), (6, 1, "A"),
        ])
        self.assertEqual({file.name: file.read_bytes() for file in previous.iterdir()},
                         {"summary.json": b"previous output"})

    def test_duplicate_run_is_rejected_from_existing_records(self) -> None:
        output = self.out / "round-00/S"
        output.mkdir(parents=True)
        log = output.with_suffix(".log")
        log.write_bytes(b"original log")
        summary = output / "summary.json"
        summary.write_bytes(b"original summary")
        record = self.out / "runs.jsonl"
        self.write_rows(record, [{"round": 0, "name": "S"}])
        before = record.read_bytes()
        code, _, stderr = self.invoke(self.run_arguments())
        self.assertEqual(code, 1)
        self.assertIn("duplicate measurement", stderr)
        self.assertEqual(record.read_bytes(), before)
        self.assertEqual(log.read_bytes(), b"original log")
        self.assertEqual(summary.read_bytes(), b"original summary")

    def test_duplicate_in_later_round_prevents_all_generation(self) -> None:
        self.out.mkdir()
        record = self.out / "runs.jsonl"
        self.write_rows(record, [{"round": 1, "name": "A"}])
        before = record.read_bytes()
        arguments = self.run_arguments()
        arguments[arguments.index("--rounds") + 1] = "2"
        code, _, stderr = self.invoke(arguments)
        self.assertEqual(code, 1)
        self.assertIn("duplicate measurement", stderr)
        self.assertEqual(record.read_bytes(), before)
        self.assertFalse((self.out / "round-00").exists())
        self.assertFalse((self.out / "round-01").exists())

    def test_existing_generator_output_is_rejected_before_any_generation(self) -> None:
        output = self.out / "round-00/A"
        output.mkdir(parents=True)
        (output / "summary.json").write_text("{}")
        code, _, stderr = self.invoke(self.run_arguments())
        self.assertEqual(code, 1)
        self.assertIn("output already exists", stderr)
        self.assertFalse((self.out / "round-00/S").exists())
        self.assertFalse((self.out / "runs.jsonl").exists())

    def test_complete_nonzero_exit_records_generator_argv_in_odd_round_order(self) -> None:
        self.write_variants([*self.variants, self.variant("B", "A")])
        launches_path = self.root / "argv.jsonl"
        for exit_code in (-6, 7):
            with self.subTest(exit_code=exit_code):
                self.out = self.root / f"complete-{exit_code}"
                launches_path.write_text("", encoding="utf-8")
                arguments = self.run_arguments()
                arguments[arguments.index("--round-start") + 1] = "5"
                self.scenario["exit_code"] = exit_code
                self.write_scenario()
                code, stdout, stderr = self.invoke(arguments)
                self.assertEqual((code, stdout), (0, ""), stderr)
                rows = self.read_rows(self.out / "runs.jsonl")
                self.assertEqual([(row["round"], row["position"], row["name"], row["exit_code"]) for row in rows], [
                    (5, 0, "B", exit_code), (5, 1, "A", exit_code), (5, 2, "S", exit_code),
                ])
                launches = self.read_rows(launches_path)
                issued = [(Path(args[args.index("--output-dir") + 1]).name, args[args.index("--seed") + 1])
                          for args in launches]
                self.assertEqual(issued, [(row["name"], "17") for row in rows])
                warnings = stderr.splitlines()
                self.assertEqual(len(warnings), len(rows))
                for row, warning in zip(rows, warnings, strict=True):
                    name = row["name"]
                    output = self.out / "round-05" / name
                    log = output.with_suffix(".log")
                    self.assertEqual(row["elapsed_seconds"], 2.5)
                    self.assertEqual(row["training_positions"], 40)
                    self.assertEqual(row["positions_per_second"], 16.0)
                    self.assertEqual(list(output.glob("*.mnsd")), [])
                    self.assertTrue((output / "summary.json").is_file())
                    self.assertTrue((output / "chunk-00000.json").is_file())
                    self.assertIn("elapsed_seconds: 2.500000", log.read_text())
                    self.assertIn("round=5", warning)
                    self.assertIn(f"name={name}", warning)
                    self.assertIn(f"code {exit_code}", warning)
                    self.assertIn(str(log), warning)

    def test_record_write_failure_preserves_games_and_stops(self) -> None:
        self.scenario["block_record"] = True
        self.write_scenario()
        code, _, stderr = self.invoke(self.run_arguments())
        self.assertEqual(code, 1)
        self.assertIn(str(self.out / "runs.jsonl"), stderr)
        self.assertTrue((self.out / "runs.jsonl").is_dir())
        self.assertFalse((self.out / "round-00/A").exists())
        self.assertEqual((self.out / "round-00/S/chunk-00000.mnsd").read_bytes(), b"games")
        self.assertEqual((self.out / "round-00/S/chunk-00000.resigned.mnsd").read_bytes(), b"resigned games")

    def test_report_rejects_non_integer_summary_counts(self) -> None:
        original = self.scenario["summary"]
        invalid = [{name: value for name, value in original.items() if name != "plies"},
                   {**original, "full_searches": "44"}, {**original, "fast_searches": True},
                   {**original, "games": -1}, []]
        self.out.mkdir()
        for summary in invalid:
            with self.subTest(summary=summary), self.assertRaisesRegex(ValueError, "summary.json"):
                (self.out / "summary.json").write_text(json.dumps(summary), encoding="utf-8")
                measure._report(self.out, "\n".join(self.scenario["stdout"]))

    def report_with(self, lines):
        self.out.mkdir(exist_ok=True)
        (self.out / "summary.json").write_text(json.dumps(self.scenario["summary"]), encoding="utf-8")
        return measure._report(self.out, "\n".join(lines))

    def test_report_rejects_duplicate_stdout_fields(self) -> None:
        for duplicate in (f"network_sha256: {CHECKSUM}", "elapsed_seconds: 3"):
            with self.subTest(duplicate=duplicate), self.assertRaisesRegex(ValueError, "duplicate field"):
                self.report_with([*self.scenario["stdout"], duplicate])

    def test_report_requires_strictly_positive_elapsed_seconds(self) -> None:
        checksum = f"network_sha256: {CHECKSUM}"
        for lines in ([checksum], *([checksum, f"elapsed_seconds: {value}"]
                       for value in ("0", "-1", "NaN", "Infinity", "true", '"2.5"', "invalid"))):
            with self.subTest(lines=lines), self.assertRaisesRegex(ValueError, "elapsed_seconds"):
                self.report_with(lines)

    def test_report_requires_a_sha256_checksum(self) -> None:
        elapsed = "elapsed_seconds: 2.5"
        for lines in ([elapsed], ["network_sha256: invalid", elapsed]):
            with self.subTest(lines=lines), self.assertRaisesRegex(ValueError, "network_sha256"):
                self.report_with(lines)

    def test_incomplete_nonzero_exit_preserves_game_files(self) -> None:
        self.scenario.update(stderr=self.scenario["stdout"], stdout=[], exit_code=-6)
        self.write_scenario()
        code, _, stderr = self.invoke(self.run_arguments())
        self.assertEqual(code, 1)
        self.assertIn("code -6", stderr)
        self.assertIn("network_sha256", stderr)
        self.assertIn(str(self.out / "round-00/S.log"), stderr)
        self.assertFalse((self.out / "runs.jsonl").exists())
        self.assertFalse((self.out / "round-00/A").exists())
        output = self.out / "round-00/S"
        self.assertEqual((output / "chunk-00000.mnsd").read_bytes(), b"games")
        self.assertEqual((output / "chunk-00000.resigned.mnsd").read_bytes(), b"resigned games")

    def test_missing_summary_preserves_log_and_games_for_nonzero_exit(self) -> None:
        captured_stdout = "\n".join(self.scenario["stdout"]) + "\n"
        log_bytes = ("generator diagnostic\n" + captured_stdout).encode()
        games = {"chunk-00000.mnsd": b"games", "chunk-00000.resigned.mnsd": b"resigned games"}

        def incomplete_result(_args, _variant, output, _games, _chunks):
            output.mkdir(parents=True)
            output.with_suffix(".log").write_bytes(log_bytes)
            for name, content in games.items():
                (output / name).write_bytes(content)
            return 7, captured_stdout

        with patch.object(measure, "_generate", side_effect=incomplete_result):
            code, _, stderr = self.invoke(self.run_arguments())
        output = self.out / "round-00/S"
        log = output.with_suffix(".log")
        self.assertEqual(code, 1)
        self.assertIn("code 7", stderr)
        self.assertIn(str(log), stderr)
        self.assertIn(str(output / "summary.json"), stderr)
        self.assertEqual(log.read_bytes(), log_bytes)
        self.assertEqual({path.name: path.read_bytes() for path in output.iterdir()}, games)
        self.assertFalse((self.out / "runs.jsonl").exists())
        self.assertFalse((self.out / "round-00/A").exists())

    def test_unset_environment_is_not_filled_in(self) -> None:
        with patch.dict(os.environ, {}, clear=True):
            code, _, stderr = self.invoke(self.run_arguments())
        self.assertEqual(code, 0, stderr)
        self.assertEqual(json.loads((self.out / "round-00/S/environment.json").read_text()), {})

    def test_warm_uses_16_games_and_run_batch_size_and_measures_wall_time(self) -> None:
        with patch.object(measure.time, "perf_counter", side_effect=[10.0, 14.0, 20.0, 25.0]):
            code, _, stderr = self.invoke(self.warm_arguments())
        self.assertEqual(code, 0, stderr)
        self.assertEqual(self.read_rows(self.out / "warm.jsonl"), [
            {"name": "S", "elapsed_seconds": 4.0, "exit_code": 0},
            {"name": "A", "elapsed_seconds": 5.0, "exit_code": 0},
        ])
        for name in ("S", "A"):
            arguments = json.loads((self.out / "warm" / name / "arguments.json").read_text())
            self.assertEqual(arguments[arguments.index("--games") + 1], "16")
            self.assertEqual(arguments[arguments.index("--chunk-games") + 1], "16")
            self.assertEqual(arguments[arguments.index("--games-per-thread") + 1], "128")
            self.assertEqual(arguments[arguments.index("--threads") + 1], "6")

    def test_warm_records_failure_and_stops(self) -> None:
        self.scenario["exit_code"] = 1
        self.write_scenario()
        with patch.object(measure.time, "perf_counter", side_effect=[10.0, 13.0]):
            code, _, stderr = self.invoke(self.warm_arguments())
        self.assertEqual(code, 1)
        self.assertIn(str(self.out / "warm/S.log"), stderr)
        self.assertEqual(self.read_rows(self.out / "warm.jsonl"), [
            {"name": "S", "elapsed_seconds": 3.0, "exit_code": 1},
        ])
        self.assertFalse((self.out / "warm/A").exists())

    def assert_statistics(self, actual, expected, *approximate):
        remaining = actual.copy()
        exact = expected.copy()
        for name in approximate:
            self.assertAlmostEqual(remaining.pop(name), exact.pop(name))
        self.assertEqual(remaining, exact)

    def assert_variant_statistics(self, actual, expected):
        self.assertEqual(actual.keys(), expected.keys())
        for name, statistics in expected.items():
            with self.subTest(variant=name):
                self.assert_statistics(actual[name], statistics, "median", "width")

    def test_summary_medians_widths_and_decision_boundaries(self) -> None:
        samples = {"S": [7, 8, 9], "A": [11, 12, 13], "U": [8, 9, 10],
                   "E": [9, 10, 11], "Z": [7, 8, 9], "L": [5, 6, 7],
                   "F": [4, 5, 6], "W": [3, 10, 17]}
        self.write_variants([self.variant(name, None if name == "S" else "S") for name in samples])
        paths = self.write_speeds(samples)
        code, stdout, stderr = self.invoke([
            "summarize", "--variants", str(self.variants_path), "--runs", *map(str, paths),
            "--round-start", "0", "--rounds", "3",
        ])
        self.assertEqual(code, 0, stderr)
        result = json.loads(stdout)
        self.assertEqual(result["rounds"], {"start": 0, "count": 3})
        self.assert_statistics(result["variants"]["S"],
                               {"median": 8, "min": 7, "max": 9, "count": 3, "width": 0.25,
                                "nonzero_exits": 0}, "median", "width")
        self.assertEqual(result["variants"]["A"]["median"], 12)
        self.assertAlmostEqual(result["variants"]["A"]["width"], 1 / 6)
        # 増分が幅と等しい候補と、低下が親の幅と等しい候補は境界の内側である。
        expected = {
            "A": (0.5, 0.25, "adopt", False),
            "U": (0.125, 0.25, "undecided", False),
            "E": (0.25, 0.25, "undecided", False),
            "Z": (0, 0.25, "reject", False),
            "L": (-0.25, 1 / 3, "reject", False),
            "F": (-0.375, 0.4, "reject", True),
            "W": (0.25, 1.4, "undecided", False),
        }
        self.assertEqual(set(result["comparisons"]), set(expected))
        for name, (increment, threshold, decision, slower) in expected.items():
            with self.subTest(name=name):
                comparison = result["comparisons"][name]
                self.assertEqual(comparison["parent"], "S")
                self.assertAlmostEqual(comparison["increment"], increment)
                self.assertAlmostEqual(comparison["threshold"], threshold)
                self.assertEqual(comparison["decision"], decision)
                self.assertIs(comparison["slower_beyond_width"], slower)

    def test_summary_counts_nonzero_exits_without_changing_decisions(self) -> None:
        path = self.root / "runs.jsonl"
        self.write_rows(path, [
            {"round": number, "name": name, "commit": COMMIT,
             "positions_per_second": speed, "exit_code": exit_code}
            for name, measurements in (("S", ((8, 0), (10, -6), (12, 7))),
                                       ("A", ((16, 0), (20, 0), (24, -6))))
            for number, (speed, exit_code) in enumerate(measurements)
        ])
        code, stdout, stderr = self.invoke([
            "summarize", "--variants", str(self.variants_path), "--runs", str(path),
            "--round-start", "0", "--rounds", "3",
        ])
        self.assertEqual((code, stderr), (0, ""))
        result = json.loads(stdout)
        self.assert_variant_statistics(result["variants"], {
            "S": {"median": 10, "min": 8, "max": 12, "count": 3, "width": 0.4,
                  "nonzero_exits": 2},
            "A": {"median": 20, "min": 16, "max": 24, "count": 3, "width": 0.4,
                  "nonzero_exits": 1},
        })
        self.assert_statistics(result["comparisons"]["A"], {
            "parent": "S", "increment": 1, "threshold": 0.4,
            "decision": "adopt", "slower_beyond_width": False,
        }, "increment", "threshold")

    def test_summary_requires_integer_exit_code(self) -> None:
        paths = self.write_speeds({"S": [8], "A": [12]})
        rows = self.read_rows(paths[0])
        valid = rows[0]
        invalid = [{key: value for key, value in valid.items() if key != "exit_code"}]
        invalid += [{**valid, "exit_code": value} for value in (True, False, 0.0, -6.0, "0", None)]
        for row in invalid:
            with self.subTest(row=row):
                self.write_rows(paths[0], [row, *rows[1:]])
                code, stdout, stderr = self.invoke([
                    "summarize", "--variants", str(self.variants_path), "--runs", *map(str, paths),
                    "--round-start", "0", "--rounds", "1",
                ])
                self.assertEqual((code, stdout), (1, ""))
                self.assertIn("exit_code", stderr)

    def test_summary_even_count_and_missing_rounds(self) -> None:
        variants = measure.load_variants(self.variants_path)
        result = measure.summarize(variants, self.write_speeds({"S": [2, 6], "A": [4, 8]}), 0, 2)
        self.assertEqual(result["variants"]["S"]["median"], 4)
        self.assertEqual(result["variants"]["A"]["median"], 6)
        self.assertEqual(result["variants"]["S"]["count"], 2)
        for samples, name in (({"S": [2, 6], "A": [4]}, "A"), ({"S": [2], "A": [4]}, "S")):
            with self.subTest(samples=samples), self.assertRaisesRegex(ValueError, rf"{name}:.*missing rounds.*1"):
                measure.summarize(variants, self.write_speeds(samples), 0, 2)

    def test_summary_selects_initial_five_rounds_or_eight_rounds_for_a_pair(self) -> None:
        variants = [self.variant(name, parent) for name, parent in
                    (("S", None), ("A", "S"), ("B", "A"), ("C", "B"), ("D", "C"))]
        samples = {"S": [90] * 5, "A": [95] * 5, "B": [100, 101, 102, 103, 104, 105, 106, 107],
                   "C": [103, 104, 105, 106, 107, 108, 109, 110], "D": [110] * 5}
        path = self.root / "runs.jsonl"
        self.write_rows(path, [
            {"round": number, "name": name, "commit": COMMIT, "positions_per_second": speed,
             "exit_code": 0}
            for name, speeds in samples.items() for number, speed in enumerate(speeds)
        ])
        self.write_variants(variants)
        code, stdout, stderr = self.invoke([
            "summarize", "--variants", str(self.variants_path), "--runs", str(path),
            "--round-start", "0", "--rounds", "5",
        ])
        self.assertEqual(code, 0, stderr)
        result = json.loads(stdout)
        self.assertEqual(result["rounds"], {"start": 0, "count": 5})
        self.assertEqual(set(result["variants"]), {"S", "A", "B", "C", "D"})
        for stats in result["variants"].values():
            self.assertEqual(stats["count"], 5)
        self.assertEqual(result["variants"]["B"]["median"], 102)
        self.assertEqual(result["variants"]["C"]["median"], 105)
        self.assertAlmostEqual(result["comparisons"]["C"]["increment"], 1 / 34)
        self.assertAlmostEqual(result["comparisons"]["C"]["threshold"], 2 / 51)
        self.assertEqual(result["comparisons"]["C"]["decision"], "undecided")

        self.write_variants([self.variant("B", None), self.variant("C", "B")])
        code, stdout, stderr = self.invoke([
            "summarize", "--variants", str(self.variants_path), "--runs", str(path),
            "--round-start", "0", "--rounds", "8",
        ])
        self.assertEqual(code, 0, stderr)
        result = json.loads(stdout)
        self.assertEqual(result["rounds"], {"start": 0, "count": 8})
        # 8回の中央の2値はBが103と104、Cが106と107であり、最大と最小の差はともに7である。
        self.assert_variant_statistics(result["variants"], {
            "B": {"median": 103.5, "min": 100, "max": 107, "count": 8, "width": 14 / 207,
                  "nonzero_exits": 0},
            "C": {"median": 106.5, "min": 103, "max": 110, "count": 8, "width": 14 / 213,
                  "nonzero_exits": 0},
        })
        self.assertEqual(set(result["comparisons"]), {"C"})
        comparison = result["comparisons"]["C"]
        self.assertEqual(comparison["parent"], "B")
        self.assertAlmostEqual(comparison["increment"], 2 / 69)
        self.assertAlmostEqual(comparison["threshold"], 14 / 207)
        self.assertEqual(comparison["decision"], "undecided")
        self.assertIs(comparison["slower_beyond_width"], False)

        self.write_variants(variants)
        code, stdout, stderr = self.invoke([
            "summarize", "--variants", str(self.variants_path), "--runs", str(path),
            "--round-start", "0", "--rounds", "8",
        ])
        self.assertEqual(code, 1)
        self.assertEqual(stdout, "")
        self.assertRegex(stderr, r"S:.*missing rounds.*5.*6.*7")

    def test_summary_rejects_commit_mismatch(self) -> None:
        self.variants[1]["commit"] = "b" * 40
        self.write_variants(self.variants)
        paths = self.write_speeds({"S": [8], "A": [12]})
        code, stdout, stderr = self.invoke([
            "summarize", "--variants", str(self.variants_path), "--runs", *map(str, paths),
            "--round-start", "0", "--rounds", "1",
        ])
        self.assertEqual(code, 1)
        self.assertEqual(stdout, "")
        self.assertRegex(stderr, r"A:.*commit")

    def test_summary_compares_commits_case_insensitively(self) -> None:
        path = self.root / "runs.jsonl"
        for listed, recorded in ((COMMIT, COMMIT.upper()), (COMMIT.upper(), COMMIT)):
            with self.subTest(listed=listed, recorded=recorded):
                variants = [{**variant, "commit": listed} for variant in self.variants]
                self.write_rows(path, [
                    {"round": 0, "name": name, "commit": recorded, "positions_per_second": speed,
                     "exit_code": 0}
                    for name, speed in (("S", 8), ("A", 12))
                ])
                result = measure.summarize(variants, [path], 0, 1)
                self.assertEqual(result["comparisons"]["A"]["decision"], "adopt")

    def test_summary_rejects_duplicate_round_and_name_within_and_across_files(self) -> None:
        paths = self.write_speeds({"S": [8, 10], "A": [12, 14]})
        copied = self.root / "copied.jsonl"
        copied.write_bytes(paths[0].read_bytes())
        for duplicate in (paths[0], copied):
            with self.subTest(duplicate=duplicate), self.assertRaisesRegex(
                    ValueError, r"duplicate measurement: round=0, name=S"):
                measure.summarize(self.variants, [*paths, duplicate], 0, 2)
        rows = self.read_rows(paths[0])
        self.write_rows(paths[0], [*rows, rows[0]])
        with self.assertRaisesRegex(ValueError, r"duplicate measurement: round=0, name=S"):
            measure.summarize(self.variants, paths, 0, 2)

    def test_summary_ignores_unselected_rounds_and_names(self) -> None:
        path = self.root / "runs.jsonl"
        rows = [
            {"round": number, "name": name, "commit": COMMIT, "positions_per_second": speed,
             "exit_code": 0}
            for number, name, speed in ((2, "S", 2), (3, "S", 6), (2, "A", 4), (3, "A", 8))
        ]
        # 対象外の行は形式だけを検査し、コミットの不一致や重複を集計へ持ち込まない。
        ignored = [
            {"round": number, "name": name, "commit": "f" * 40, "positions_per_second": 1000,
             "exit_code": -6}
            for number, name in ((1, "S"), (4, "S"), (2, "outside"))
        ]
        self.write_rows(path, [*ignored, *rows, *ignored])
        result = measure.summarize(self.variants, [path], 2, 2)
        self.assertEqual(result["rounds"], {"start": 2, "count": 2})
        self.assert_variant_statistics(result["variants"], {
            "S": {"median": 4, "min": 2, "max": 6, "count": 2, "width": 1, "nonzero_exits": 0},
            "A": {"median": 6, "min": 4, "max": 8, "count": 2, "width": 2 / 3, "nonzero_exits": 0},
        })
        self.assertEqual(set(result["comparisons"]), {"A"})

    def test_summary_missing_candidate_or_parent_fails_without_partial_output(self) -> None:
        for samples in ({"S": [8]}, {"A": [12]}, {}):
            with self.subTest(samples=samples):
                paths = self.write_speeds(samples)
                code, stdout, stderr = self.invoke([
                    "summarize", "--variants", str(self.variants_path), "--runs", *map(str, paths),
                    "--round-start", "0", "--rounds", "1",
                ])
                self.assertEqual(code, 1)
                self.assertEqual(stdout, "")
                missing = "A" if "S" in samples else "S"
                self.assertRegex(stderr, rf"{missing}:.*missing rounds.*0")

    def test_summary_rejects_invalid_speed_and_zero_median(self) -> None:
        variants = measure.load_variants(self.variants_path)
        for value in (-1, True, "8", None, float("nan"), float("inf"), 0):
            with self.subTest(value=value), self.assertRaises(ValueError):
                measure.summarize(variants, self.write_speeds({"S": [value], "A": [12]}), 0, 1)

    def test_summary_validates_fields_even_in_unselected_rows(self) -> None:
        paths = self.write_speeds({"S": [8], "A": [12]})
        path = self.root / "invalid.jsonl"
        invalid = {"round": (-1, True, "0", None), "name": (1, "", "../S"),
                   "commit": (1, "a" * 39, "g" * 40),
                   "exit_code": (True, 0.0, "0", None),
                   "positions_per_second": (-1, True, "8", None, float("nan"), float("inf"))}
        for number, name in ((1, "S"), (0, "outside")):
            valid = {"round": number, "name": name, "commit": COMMIT, "positions_per_second": 8,
                     "exit_code": 0}
            rows = [{key: value for key, value in valid.items() if key != field} for field in valid]
            rows += [{**valid, field: value} for field, values in invalid.items() for value in values]
            for row in rows:
                with self.subTest(row=row), self.assertRaises(ValueError):
                    self.write_rows(path, [row])
                    measure.summarize(self.variants, [*paths, path], 0, 1)

    def test_summary_rejects_malformed_rows(self) -> None:
        paths = self.write_speeds({"S": [8], "A": [12]})
        path = self.root / "invalid.jsonl"
        for row in ('[]', 'null', '{', '', '{"name":"S","name":"A","positions_per_second":8}'):
            with self.subTest(row=row):
                path.write_text(row + "\n")
                with self.assertRaises(ValueError):
                    measure.summarize(self.variants, [*paths, path], 0, 1)

    def test_variants_reject_missing_extra_duplicate_and_unknown_parent(self) -> None:
        cases = [
            ([{key: value for key, value in self.variants[0].items() if key != "network"}], "network"),
            ([{**self.variants[0], "extra": 1}], "extra"),
            ([self.variants[0], self.variants[0]], "duplicate name"),
            ([self.variant("A", "missing")], "unknown parent"),
        ]
        for variants, message in cases:
            with self.subTest(variants=variants):
                self.write_variants(variants)
                with self.assertRaisesRegex(ValueError, message):
                    measure.load_variants(self.variants_path)

    def test_variants_reject_wrong_types_paths_and_commit(self) -> None:
        for field, value in (
            ("name", 1), ("name", "../S"), ("name", "."), ("name", ""),
            ("parent", []), ("commit", 123), ("commit", "a" * 39), ("commit", "g" * 40),
            ("network", None), ("network", "relative.onnx"),
            ("network", str(self.root / "missing.onnx")), ("network", str(self.root)),
            ("minase", False), ("minase", str(self.root / "missing-minase")),
        ):
            with self.subTest(field=field, value=value):
                self.write_variants([{**self.variants[0], field: value}])
                with self.assertRaises(ValueError):
                    measure.load_variants(self.variants_path)
        for value in ({}, [], [1]):
            with self.subTest(value=value):
                self.write_variants(value)
                with self.assertRaises(ValueError):
                    measure.load_variants(self.variants_path)

    def test_invalid_later_variant_fails_before_generation(self) -> None:
        self.variants[1]["network"] = str(self.root / "missing.onnx")
        self.write_variants(self.variants)
        code, _, stderr = self.invoke(self.run_arguments())
        self.assertEqual(code, 1)
        self.assertIn("network", stderr)
        self.assertFalse(self.out.exists())

    def test_all_arguments_are_required(self) -> None:
        for complete in (self.warm_arguments(), self.run_arguments(),
                         ["summarize", "--variants", str(self.variants_path), "--runs", "runs.jsonl",
                          "--round-start", "0", "--rounds", "1"]):
            for index in range(1, len(complete), 2):
                with self.subTest(command=complete[0], missing=complete[index]):
                    code, _, stderr = self.invoke(complete[:index] + complete[index + 2:])
                    self.assertEqual(code, 1)
                    self.assertIn(complete[index], stderr)
        self.assertFalse(self.out.exists())

    def test_summary_rejects_invalid_round_arguments(self) -> None:
        for option, value in (("--round-start", "-1"), ("--round-start", "1.5"),
                              ("--rounds", "0"), ("--rounds", "-1"), ("--rounds", "1.5")):
            with self.subTest(option=option, value=value):
                arguments = ["summarize", "--variants", str(self.variants_path), "--runs", "runs.jsonl",
                             "--round-start", "0", "--rounds", "1"]
                arguments[arguments.index(option) + 1] = value
                code, stdout, stderr = self.invoke(arguments)
                self.assertEqual(code, 1)
                self.assertEqual(stdout, "")
                self.assertIn(option, stderr)

    def test_invalid_numeric_arguments_fail_before_generation(self) -> None:
        for option, value in (
            ("--devices", "0"), ("--threads-per-gpu", "-1"), ("--games-per-thread", "0"),
            ("--simulations", "0"), ("--round-start", "-1"), ("--rounds", "0"),
            ("--games", "0"), ("--chunk-games", "0"), ("--seed", "-1"), ("--seed", str(2 ** 64)),
        ):
            with self.subTest(option=option, value=value):
                arguments = self.run_arguments()
                arguments[arguments.index(option) + 1] = value
                code, _, stderr = self.invoke(arguments)
                self.assertEqual(code, 1)
                self.assertIn(option, stderr)
        self.assertFalse(self.out.exists())


if __name__ == "__main__":
    unittest.main()
