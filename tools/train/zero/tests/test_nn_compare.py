"""独立に組み立てた推論結果で、方策と価値の照合条件を検証する。"""

from copy import deepcopy
import json
import math
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest

from nn_compare import compare, main, read_result
from tests.cli import invoke_main


ZERO = Path(__file__).resolve().parents[1]


def inference_result(logits: list[list[float]], values: list[float]) -> dict:
    return {
        "network_sha256": "0123456789abcdef" * 4,
        "positions": [
            {
                "sfen": f"12/12/12/12/12/12/12/12/12/12/12/12 b - {index + 1}",
                "value": value,
                "moves": [[label, logit] for label, logit in enumerate(position_logits)],
            }
            for index, (position_logits, value) in enumerate(zip(logits, values, strict=True))
        ],
    }


class CompareTests(unittest.TestCase):
    def setUp(self) -> None:
        directory = tempfile.TemporaryDirectory(prefix="minase-nn-compare-test-")
        self.addCleanup(directory.cleanup)
        self.root = Path(directory.name)

    def run_cli(self, reference: dict, candidate: dict, arguments: list[str]) -> subprocess.CompletedProcess[str]:
        reference_path = self.root / "reference.json"
        candidate_path = self.root / "candidate.json"
        reference_path.write_text(json.dumps(reference), encoding="utf-8")
        candidate_path.write_text(json.dumps(candidate), encoding="utf-8")
        return subprocess.run(
            [sys.executable, str(ZERO / "nn_compare.py"),
             "--reference", str(reference_path), "--candidate", str(candidate_path), *arguments],
            capture_output=True, text=True, timeout=10,
        )

    def arguments(self, options: list[str]) -> list[str]:
        return ["--reference", str(self.root / "reference.json"),
                "--candidate", str(self.root / "candidate.json"), *options]

    def test_proportional_error_passes_probabilities_but_fails_fp16_logits(self) -> None:
        reference = inference_result([[12.0, 10.0, 8.0]], [0.5])
        candidate = inference_result([[logit * 1.003 for logit in (12.0, 10.0, 8.0)]], [0.5])
        for policy, expected_code in (("probabilities", 0), ("fp16-logits", 1)):
            with self.subTest(policy=policy):
                result = self.run_cli(reference, candidate, [
                    "--policy", policy, "--policy-tolerance", "1e-2", "--value-tolerance", "0",
                ])
                self.assertEqual(result.returncode, expected_code, result.stderr)
                self.assertEqual(len(result.stdout.splitlines()), 1)
                summary = json.loads(result.stdout)
                if expected_code:
                    self.assertIn("comparison failed:", result.stderr)
                else:
                    self.assertEqual(result.stderr, "")
                self.assertAlmostEqual(summary["max_logit_abs_diff"], 0.036, places=14)
                self.assertLess(summary["max_probability_abs_diff"], 1e-2)

    def test_adjacent_move_logits_are_rejected_in_probability_mode(self) -> None:
        reference = inference_result([[8.0, 1.0, 0.0]], [0.5])
        candidate = inference_result([[1.0, 0.0, 8.0]], [0.5])
        summary, problems = compare(reference, candidate, "probabilities", 1e-2, 0)
        self.assertTrue(problems)
        self.assertGreater(summary["max_probability_abs_diff"], 0.9)

    def test_value_tolerance_is_independent_of_policy_tolerance(self) -> None:
        reference = inference_result([[2.0, 1.0]], [0.0])
        candidate = inference_result([[2.0, 1.0]], [0.015])
        for policy in ("fp16-logits", "probabilities"):
            for tolerance, fails in ((2e-2, False), (1e-2, True)):
                with self.subTest(policy=policy, tolerance=tolerance):
                    summary, problems = compare(reference, candidate, policy, 0, tolerance)
                    self.assertEqual(bool(problems), fails, problems)
                    self.assertAlmostEqual(summary["max_value_abs_diff"], 0.015)
                    self.assertEqual(summary["max_probability_abs_diff"], 0.0)

    def test_probability_difference_matches_independent_softmax_in_both_modes(self) -> None:
        reference_logits = [[2.0, -1.0, 0.0], [10.0, 8.0]]
        candidate_logits = [[1.75, -0.5, 0.25], [10.0, 8.5]]
        # 小さな入力では、最大値を引かずに定義式から参照確率を計算できる。
        differences = []
        for left, right in zip(reference_logits, candidate_logits, strict=True):
            left_weights = [math.exp(logit) for logit in left]
            right_weights = [math.exp(logit) for logit in right]
            differences.extend(
                abs(left_weight / math.fsum(left_weights) - right_weight / math.fsum(right_weights))
                for left_weight, right_weight in zip(left_weights, right_weights, strict=True)
            )
        expected = max(differences)
        reference = inference_result(reference_logits, [0.25, 0.75])
        candidate = inference_result(candidate_logits, [0.25, 0.75])
        for policy in ("fp16-logits", "probabilities"):
            with self.subTest(policy=policy):
                summary, problems = compare(reference, candidate, policy, 1, 0)
                self.assertEqual(problems, [])
                self.assertEqual(summary["positions"], 2)
                self.assertAlmostEqual(summary["max_probability_abs_diff"], expected, delta=1e-15)

    def test_softmax_is_stable_and_invariant_under_each_positions_constant_shift(self) -> None:
        reference = inference_result([[1000.0, 1001.0, 999.0], [-1000.0, -999.0]], [0.25, 0.75])
        candidate = inference_result([[-1000.0, -999.0, -1001.0], [1000.0, 1001.0]], [0.25, 0.75])
        summary, problems = compare(reference, candidate, "probabilities", 0, 0)
        self.assertEqual(problems, [])
        self.assertEqual(summary["max_probability_abs_diff"], 0.0)
        self.assertEqual(summary["max_logit_abs_diff"], 2000.0)

    def test_tolerance_boundary_is_inclusive(self) -> None:
        reference = inference_result([[0.0, 0.0]], [0.0])
        for policy, logits, tolerance in (
            ("fp16-logits", [[0.125, 0.0]], 0.125 - 2 ** -24),
            ("probabilities", [[0.0, -1000.0]], 0.5),
        ):
            candidate = inference_result(logits, [0.25])
            for limit, fails in ((tolerance, False), (math.nextafter(tolerance, 0.0), True)):
                with self.subTest(policy=policy, limit=limit):
                    _, problems = compare(reference, candidate, policy, limit, 0.25)
                    self.assertEqual(bool(problems), fails, problems)

    def test_best_move_mismatch_is_reported_without_failing(self) -> None:
        reference = inference_result([[0.0, 0.001]], [0.5])
        candidate = inference_result([[0.002, 0.0]], [0.5])
        for policy in ("fp16-logits", "probabilities"):
            with self.subTest(policy=policy):
                summary, problems = compare(reference, candidate, policy, 1e-2, 0)
                self.assertEqual(problems, [])
                self.assertEqual(summary["best_move_mismatches"], 1)
                self.assertEqual(summary["best_move_mismatch_gaps"], [[0, 0.001]])

    def test_zero_tolerances_accept_identical_outputs_including_empty_moves(self) -> None:
        reference = inference_result([[2.0, 1.0], []], [0.5, 1.0])
        for policy in ("fp16-logits", "probabilities"):
            with self.subTest(policy=policy):
                summary, problems = compare(reference, reference, policy, 0, 0)
                self.assertEqual(problems, [])
                self.assertEqual(summary["max_probability_abs_diff"], 0.0)

    def test_each_comparison_option_is_required(self) -> None:
        options = ["--policy", "probabilities", "--policy-tolerance", "0.01", "--value-tolerance", "0.02"]
        for index in (0, 2, 4):
            with self.subTest(missing=options[index]):
                result = invoke_main(main, self.arguments(options[:index] + options[index + 2:]))
                self.assertEqual(result.returncode, 2, result.stderr)
                self.assertIn(options[index], result.stderr)

    def test_old_tolerance_option_is_rejected(self) -> None:
        options = ["--policy", "fp16-logits", "--policy-tolerance", "0.01", "--value-tolerance", "0.02"]
        result = invoke_main(main, self.arguments([*options, "--tolerance", "0.01"]))
        self.assertEqual(result.returncode, 2, result.stderr)
        self.assertIn("unrecognized arguments: --tolerance", result.stderr)

    def test_invalid_policy_is_rejected(self) -> None:
        for policy in ("invalid", "logits"):
            with self.subTest(policy=policy):
                result = invoke_main(main, self.arguments([
                    "--policy", policy, "--policy-tolerance", "0.01", "--value-tolerance", "0.02",
                ]))
                self.assertEqual(result.returncode, 2, result.stderr)
                self.assertIn("--policy", result.stderr)

    def test_rounded_reference_passes_and_summary_keeps_unrounded_difference(self) -> None:
        # 12の1目盛りは2^-7。12 + 2^-8は中点なので、偶数側の12へ丸める。
        reference = inference_result([[12.0 + 2 ** -8, -12.0 - 2 ** -8]], [0.5])
        candidate = inference_result([[12.0, -12.0]], [0.5])
        summary, problems = compare(reference, candidate, "fp16-logits", 0, 0)
        self.assertEqual(problems, [])
        self.assertEqual(summary["max_logit_abs_diff"], 2 ** -8)
        self.assertEqual(set(summary), {
            "positions", "max_logit_abs_diff", "max_probability_abs_diff", "max_value_abs_diff",
            "best_move_mismatches", "best_move_mismatch_gaps",
        })

    def test_fp16_step_plus_tolerance_accepts_inside_and_rejects_outside(self) -> None:
        # 1 + 2^-12は1へ丸まり、その1目盛りは2^-10。両符号・両方向で境界を挟む。
        for sign in (1, -1):
            reference = inference_result([[sign * (1.0 + 2 ** -12), 0.0]], [0.5])
            for direction in (1, -1):
                for excess, fails in ((-1e-7, False), (1e-7, True)):
                    with self.subTest(sign=sign, direction=direction, excess=excess):
                        logit = sign + direction * (2 ** -10 + 1e-4 + excess)
                        candidate = inference_result([[logit, 0.0]], [0.5])
                        _, problems = compare(reference, candidate, "fp16-logits", 1e-4, 0)
                        self.assertEqual(bool(problems), fails, problems)

    def test_fp16_midpoints_round_to_even_and_step_uses_rounded_exponent(self) -> None:
        # 1付近の中点は偶数側へ丸まる。2へ切り上がると1目盛りは2^-9になる。
        for reference_logit, rounded, step, direction in (
            (1.0 + 2 ** -11, 1.0, 2 ** -10, -1),
            (1.0 + 3 * 2 ** -11, 1.0 + 2 ** -9, 2 ** -10, 1),
            (2.0 - 2 ** -11, 2.0, 2 ** -9, 1),
        ):
            for sign in (1, -1):
                with self.subTest(reference=reference_logit, sign=sign):
                    reference = inference_result([[sign * reference_logit]], [0.5])
                    candidate = inference_result([[sign * (rounded + direction * step)]], [0.5])
                    _, problems = compare(reference, candidate, "fp16-logits", 0, 0)
                    self.assertEqual(problems, [])

    def test_zero_and_subnormal_logits_allow_one_minimum_step(self) -> None:
        # 0と非正規化数の1目盛りは2^-24。3 * 2^-25は偶数側の2^-23へ丸まる。
        for reference_logit, rounded in (
            (0.0, 0.0), (2 ** -26, 0.0), (2 ** -24, 2 ** -24),
            (3 * 2 ** -25, 2 ** -23), (2 ** -14 - 2 ** -24, 2 ** -14 - 2 ** -24),
            (2 ** -14, 2 ** -14),
        ):
            for sign in (1, -1):
                for excess, fails in ((0.0, False), (2 ** -30, True)):
                    with self.subTest(reference=reference_logit, sign=sign, excess=excess):
                        reference = inference_result([[sign * reference_logit]], [0.5])
                        candidate = inference_result([[sign * (rounded + 2 ** -24 + excess)]], [0.5])
                        _, problems = compare(reference, candidate, "fp16-logits", 0, 0)
                        self.assertEqual(bool(problems), fails, problems)

    def test_fp16_overflow_in_reference_is_reported_without_losing_summary(self) -> None:
        # 最大有限値65504と次の指数の境界65536の中点65520は無限大へ丸まる。
        for logit in (65520.0, -65520.0, 1e10):
            with self.subTest(logit=logit):
                reference = inference_result([[0.0], [0.0, logit]], [0.25, 0.75])
                summary, problems = compare(reference, reference, "fp16-logits", 1e10, 0)
                self.assertTrue(any(all(term in problem for term in ("reference position 1", "label 1", "FP16"))
                                    for problem in problems), problems)
                self.assertEqual(summary["max_logit_abs_diff"], 0.0)
        # 65504を超えても65520未満なら、丸めた値は有限である。
        reference = inference_result([[65519.0, -65519.0]], [0.5])
        candidate = inference_result([[65504.0, -65504.0]], [0.5])
        summary, problems = compare(reference, candidate, "fp16-logits", 0, 0)
        self.assertEqual(problems, [])
        self.assertEqual(summary["max_logit_abs_diff"], 15.0)

    def test_negative_and_nonfinite_tolerances_are_argument_errors(self) -> None:
        for option in ("--policy-tolerance", "--value-tolerance"):
            for invalid in ("-0.01", "nan", "inf", "-inf"):
                with self.subTest(option=option, invalid=invalid):
                    options = {"--policy": "probabilities", "--policy-tolerance": "0", "--value-tolerance": "0"}
                    options[option] = invalid
                    result = invoke_main(main, self.arguments([f"{key}={value}" for key, value in options.items()]))
                    self.assertEqual(result.returncode, 2, result.stderr)
                    self.assertIn(option, result.stderr)

    def test_identity_mismatches_are_rejected_even_with_matching_values(self) -> None:
        reference = inference_result([[0.0, 0.0]], [0.5])
        for field in ("network_sha256", "sfen", "labels"):
            with self.subTest(field=field):
                candidate = deepcopy(reference)
                if field == "network_sha256":
                    candidate[field] = "f" * 64
                elif field == "sfen":
                    candidate["positions"][0][field] = "12/12/12/12/12/12/12/12/12/12/12/12 w - 1"
                else:
                    candidate["positions"][0]["moves"].reverse()
                _, problems = compare(reference, candidate, "probabilities", 1, 1)
                self.assertTrue(problems)

    def test_incomparable_policy_metrics_are_null(self) -> None:
        reference = inference_result([[0.0, 1.0], [2.0, 3.0]], [0.25, 0.75])
        for mismatch in ("positions", "moves"):
            with self.subTest(mismatch=mismatch):
                candidate = deepcopy(reference)
                if mismatch == "positions":
                    candidate["positions"].pop()
                else:
                    candidate["positions"][0]["moves"].pop()
                summary, problems = compare(reference, candidate, "probabilities", 1, 1)
                self.assertTrue(problems)
                self.assertIsNone(summary["max_logit_abs_diff"])
                self.assertIsNone(summary["max_probability_abs_diff"])

    def test_nonfinite_inputs_are_rejected_and_only_affected_metrics_are_null(self) -> None:
        for side in ("reference", "candidate"):
            for field in ("logit", "value"):
                for invalid in (math.nan, math.inf, -math.inf):
                    with self.subTest(side=side, field=field, invalid=invalid):
                        reference = inference_result([[math.log(3), 0.0]], [0.25])
                        candidate = inference_result([[0.0, math.log(2)]], [0.5])
                        position = (reference if side == "reference" else candidate)["positions"][0]
                        if field == "logit":
                            position["moves"][0][1] = invalid
                        else:
                            position["value"] = invalid
                        summary, problems = compare(reference, candidate, "probabilities", 1, 1)
                        self.assertTrue(any(f"{side} position 0: non-finite {field}" in problem
                                            for problem in problems), problems)
                        # The JSON contract uses null for a metric that cannot be compared.
                        self.assertEqual(summary["max_value_abs_diff"], 0.25 if field == "logit" else None)
                        self.assertEqual(summary["best_move_mismatches"], 1 if field == "value" else None)
                        self.assertEqual(summary["best_move_mismatch_gaps"],
                                         [[0, math.log(3)]] if field == "value" else None)
                        expected_logit = math.log(3) if field == "value" else None
                        self.assertEqual(summary["max_logit_abs_diff"], expected_logit)
                        probability_diff = summary["max_probability_abs_diff"]
                        # The move distributions are (3/4, 1/4) and (1/3, 2/3).
                        self.assertEqual(None if probability_diff is None else round(probability_diff, 14),
                                         round(5 / 12, 14) if field == "value" else None)

    def test_invalid_result_structure_still_reports_probability_metric(self) -> None:
        reference = inference_result([[0.0]], [0.5])
        candidate = inference_result([], [])
        result = self.run_cli(reference, candidate, [
            "--policy", "probabilities", "--policy-tolerance", "1", "--value-tolerance", "1",
        ])
        self.assertEqual(result.returncode, 1, result.stderr)
        self.assertIn("candidate.json: positions must not be empty", result.stderr)
        self.assertEqual(len(result.stdout.splitlines()), 1)
        summary = json.loads(result.stdout)
        self.assertIsNone(summary["max_probability_abs_diff"])
        path = self.root / "candidate.json"
        with self.assertRaisesRegex(ValueError, "positions must not be empty"):
            read_result(path)


if __name__ == "__main__":
    unittest.main()
