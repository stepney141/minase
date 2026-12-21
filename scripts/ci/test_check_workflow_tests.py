#!/usr/bin/env python3
"""Tests for the CI and release test policy checker."""

import unittest
from textwrap import dedent

from check_workflow_tests import check_nextest_config, check_shell, check_workflow


class WorkflowTest(unittest.TestCase):
    def test_every_job_needs_its_own_timeout(self) -> None:
        errors = check_workflow(dedent('''\
            jobs:
              rust:
                timeout-minutes: 15
                steps:
                  - run: cargo nextest run --workspace
                  - run: scripts/ci/run_feature_only_tests.sh
              python:
                env:
                  timeout-minutes: 5
                steps:
                  - run: python3 example.py
            '''))
        self.assertEqual(len(errors), 1)
        self.assertIn("python", errors[0])
        self.assertIn("timeout-minutes", errors[0])

    def test_step_name_does_not_count_as_test_execution(self) -> None:
        errors = check_workflow(dedent('''\
            jobs:
              rust:
                timeout-minutes: 15
                steps:
                  - name: cargo nextest run --workspace
                    run: echo 'cargo nextest run --workspace'
                  - run: scripts/ci/run_feature_only_tests.sh
            '''))
        self.assertEqual(errors, ["no step runs cargo nextest run --workspace"])

    def test_feature_runner_in_name_or_echo_does_not_count(self) -> None:
        errors = check_workflow(dedent('''\
            jobs:
              rust:
                timeout-minutes: 15
                steps:
                  - run: cargo nextest run --workspace
                  - name: scripts/ci/run_feature_only_tests.sh
                    run: echo scripts/ci/run_feature_only_tests.sh
            '''))
        self.assertEqual(errors, ["no step runs scripts/ci/run_feature_only_tests.sh"])

    def test_single_package_nextest_does_not_replace_workspace_tests(self) -> None:
        errors = check_workflow(dedent('''\
            jobs:
              rust:
                timeout-minutes: 15
                steps:
                  - run: cargo nextest run -p minase
                  - run: scripts/ci/run_feature_only_tests.sh
            '''))
        self.assertEqual(errors, ["no step runs cargo nextest run --workspace"])

    def test_cargo_test_in_a_run_block_is_rejected_even_with_nextest(self) -> None:
        errors = check_workflow(dedent('''\
            jobs:
              rust:
                timeout-minutes: 15
                steps:
                  - run: |
                      cargo nextest run --workspace
                      cargo test --workspace --doc
                      cargo test --workspace
                      scripts/ci/run_feature_only_tests.sh
            '''))
        self.assertEqual(len(errors), 1)
        self.assertIn("cargo test --workspace:", errors[0])

    def test_multiline_run_with_nextest_and_doctests_is_allowed(self) -> None:
        self.assertEqual(check_workflow(dedent('''\
            jobs:
              rust:
                timeout-minutes: 15
                steps:
                  - run: |
                      cargo nextest run --workspace
                      cargo test --workspace --doc
                      scripts/ci/run_feature_only_tests.sh
            ''')), [])

    def test_run_block_heredoc_is_data(self) -> None:
        text = dedent('''\
            jobs:
              rust:
                timeout-minutes: 15
                steps:
                  - run: |
                      cat <<'END'
                      cargo test --workspace
                      END
                      cargo nextest run --workspace
                      scripts/ci/run_feature_only_tests.sh
            ''')
        self.assertEqual(check_workflow(text), [])

    def test_ci_workflow_requires_lishogi_bot_unit_and_integration_suites(self) -> None:
        missing_both = dedent('''\
            jobs:
              rust:
                timeout-minutes: 20
                steps:
                  - run: cargo nextest run --workspace
                  - run: scripts/ci/run_feature_only_tests.sh
              python:
                timeout-minutes: 5
                steps:
                  - name: python3 tools/lishogi-bot/tests/strict_run.py unit
                    run: echo 'python3 tools/lishogi-bot/tests/strict_run.py unit'
            ''')
        self.assertEqual(
            check_workflow(missing_both, require_lishogi_bot_tests=True),
            [
                "no step runs python3 tools/lishogi-bot/tests/strict_run.py unit",
                "no step runs python3 tools/lishogi-bot/tests/strict_run.py integration",
            ],
        )

        complete = dedent('''\
            jobs:
              rust:
                timeout-minutes: 20
                steps:
                  - run: cargo nextest run --workspace
                  - run: scripts/ci/run_feature_only_tests.sh
                  - run: |
                      cargo build --locked -p minase --bin minase
                      MINASE_BIN="$PWD/target/debug/minase" MINASE_TEST_NET="$PWD/crates/minase/nets/test-layer-stack.bin" python3 tools/lishogi-bot/tests/strict_run.py integration
              python:
                timeout-minutes: 5
                steps:
                  - run: python3 tools/lishogi-bot/tests/strict_run.py unit
            ''')
        self.assertEqual(check_workflow(complete, require_lishogi_bot_tests=True), [])

        missing_env_or_build = dedent('''\
            jobs:
              rust:
                timeout-minutes: 20
                steps:
                  - run: cargo nextest run --workspace
                  - run: scripts/ci/run_feature_only_tests.sh
                  - run: python3 tools/lishogi-bot/tests/strict_run.py integration
              python:
                timeout-minutes: 5
                steps:
                  - run: python3 tools/lishogi-bot/tests/strict_run.py unit
            ''')
        self.assertEqual(
            check_workflow(missing_env_or_build, require_lishogi_bot_tests=True),
            ["no step runs python3 tools/lishogi-bot/tests/strict_run.py integration"],
        )


class ShellTest(unittest.TestCase):
    def test_only_discovery_and_doctests_may_use_cargo_test(self) -> None:
        text = dedent('''\
            cargo test -p minase --lib -- --list --format terse | sort
            cargo test --workspace --doc
            cargo nextest run -p minase --lib -- --exact foo
            ''')
        self.assertEqual(check_shell(text, require_nextest=True), [])

    def test_listing_does_not_count_as_execution(self) -> None:
        self.assertEqual(
            check_shell('cargo test -- --list', require_nextest=True),
            ['script does not run cargo nextest run'],
        )
        self.assertEqual(check_shell('cargo test -- --list', require_nextest=False), [])

    def test_flags_on_wrong_side_of_separator_do_not_exempt_execution(self) -> None:
        for command in ('cargo test -- --doc', 'cargo test --list'):
            with self.subTest(command=command):
                errors = check_shell(command, require_nextest=False)
                self.assertEqual(len(errors), 1)
                self.assertIn(command, errors[0])

    def test_nextest_after_multiline_python_argument_counts(self) -> None:
        text = dedent("""\
            python3 -c '
            print("ok")
            '
            cargo nextest run --workspace
            """)
        self.assertEqual(check_shell(text, require_nextest=True), [])

    def test_cargo_test_outside_multiline_argument_is_rejected(self) -> None:
        python = "python3 -c '\nprint(1)\n'\n"
        cargo = "cargo test --workspace\n"
        for text in (python + cargo, cargo + python):
            with self.subTest(text=text):
                errors = check_shell(text, require_nextest=False)
                self.assertEqual(len(errors), 1)
                self.assertIn("cargo test --workspace:", errors[0])

    def test_cargo_test_in_a_multiline_argument_is_data(self) -> None:
        text = dedent('''\
            python3 -c '
            print("""
            cargo test --workspace
            """)
            '
            ''')
        self.assertEqual(check_shell(text, require_nextest=False), [])

    def test_cargo_test_in_heredoc_is_data(self) -> None:
        text = dedent("""\
            cat <<'END'
            cargo test --workspace
            END
            cargo nextest run --workspace
            """)
        self.assertEqual(check_shell(text, require_nextest=True), [])

    def test_cargo_test_in_comment_is_not_a_command(self) -> None:
        text = "  # cargo test --workspace\ncargo nextest run --workspace\n"
        self.assertEqual(check_shell(text, require_nextest=True), [])


class ConfigTest(unittest.TestCase):
    def test_default_timeout_has_the_required_values(self) -> None:
        self.assertEqual(check_nextest_config(
            '[profile.default]\nslow-timeout = { period = "60s", terminate-after = 2 }'
        ), [])

    def test_timeout_cannot_be_missing_or_changed(self) -> None:
        for text in (
            '[profile.default]\nslow-timeout = { period = "60s" }',
            '[profile.ci]\nslow-timeout = { period = "60s", terminate-after = 2 }',
            '[profile.default]\nslow-timeout = { period = "30s", terminate-after = 2 }',
            '[profile.default]\nslow-timeout = { period = "60s", terminate-after = 3 }',
            '[profile.default]\nslow-timeout = { period = "60s", terminate-after = 2.0 }',
        ):
            with self.subTest(text=text):
                errors = check_nextest_config(text)
                self.assertEqual(len(errors), 1)
                self.assertIn("[profile.default]", errors[0])
                self.assertIn("terminate-after = 2", errors[0])


if __name__ == "__main__":
    unittest.main()
