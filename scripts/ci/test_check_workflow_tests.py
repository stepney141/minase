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

    def test_reusable_workflow_call_job_needs_no_timeout_but_must_be_present(self) -> None:
        reusable = "./.github/workflows/_release-verify.yml"
        valid = dedent(f'''\
            jobs:
              verify:
                uses: {reusable}
              publish:
                timeout-minutes: 10
                steps:
                  - run: python3 scripts/release/release_checks.py publish-draft
            ''')
        self.assertEqual(
            check_workflow(
                valid,
                require_test_runners=False,
                required_reusable_workflows=(reusable,),
            ),
            [],
        )

        missing_call = dedent('''\
            jobs:
              publish:
                timeout-minutes: 10
                steps:
                  - run: python3 scripts/release/release_checks.py publish-draft
            ''')
        errors = check_workflow(
            missing_call,
            require_test_runners=False,
            required_reusable_workflows=(reusable,),
        )
        self.assertEqual(len(errors), 1, errors)
        self.assertIn(reusable, errors[0])

        both_uses_and_steps = dedent(f'''\
            jobs:
              verify:
                uses: {reusable}
                steps:
                  - run: echo nope
            ''')
        errors = check_workflow(
            both_uses_and_steps,
            require_test_runners=False,
            required_reusable_workflows=(reusable,),
        )
        self.assertEqual(len(errors), 1, errors)
        self.assertIn("both uses and steps", errors[0])

        cargo_test_in_caller = dedent(f'''\
            jobs:
              verify:
                uses: {reusable}
              publish:
                timeout-minutes: 10
                steps:
                  - run: cargo test --workspace
            ''')
        errors = check_workflow(
            cargo_test_in_caller,
            require_test_runners=False,
            required_reusable_workflows=(reusable,),
        )
        self.assertEqual(len(errors), 1, errors)
        self.assertIn("cargo test --workspace:", errors[0])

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
        self.assertEqual(len(errors), 1, errors)
        self.assertIn("cargo nextest run --workspace", errors[0])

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
        self.assertEqual(len(errors), 1, errors)
        self.assertIn("scripts/ci/run_feature_only_tests.sh", errors[0])

    def test_single_package_nextest_does_not_replace_workspace_tests(self) -> None:
        errors = check_workflow(dedent('''\
            jobs:
              rust:
                timeout-minutes: 15
                steps:
                  - run: cargo nextest run -p minase
                  - run: scripts/ci/run_feature_only_tests.sh
            '''))
        self.assertEqual(len(errors), 1, errors)
        self.assertIn("cargo nextest run --workspace", errors[0])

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
        unit = "python3 tools/lishogi-bot/tests/strict_run.py unit"
        integration = "python3 tools/lishogi-bot/tests/strict_run.py integration"
        errors = check_workflow(missing_both, require_lishogi_bot_tests=True)
        self.assertEqual(len(errors), 2, errors)
        for command in (unit, integration):
            self.assertEqual(sum(command in error for error in errors), 1, errors)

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

        build = "cargo build --locked -p minase --bin minase"
        bin_env = 'MINASE_BIN="$PWD/target/debug/minase" '
        net_env = 'MINASE_TEST_NET="$PWD/crates/minase/nets/test-layer-stack.bin" '
        run = bin_env + net_env + integration
        earlier_job = (
            "jobs:\n"
            "  build:\n"
            "    timeout-minutes: 5\n"
            "    steps:\n"
            f"      - run: {build}\n"
        )
        for case, workflow in (
            ("no prerequisites", complete.replace(f"{build}\n          {run}", integration)),
            ("no build", complete.replace(f"          {build}\n", "")),
            ("missing MINASE_BIN", complete.replace(bin_env, "")),
            ("missing MINASE_TEST_NET", complete.replace(net_env, "")),
            ("late build", complete.replace(f"{build}\n          {run}", f"{run}\n          {build}")),
            ("build in earlier job", complete.replace("jobs:\n", earlier_job, 1)
             .replace(f"          {build}\n", "")),
        ):
            with self.subTest(case=case):
                errors = check_workflow(workflow, require_lishogi_bot_tests=True)
                self.assertEqual(len(errors), 1, errors)
                self.assertIn(integration, errors[0])

    def test_desktop_workflow_requires_nextest_without_engine_feature_script(self) -> None:
        valid_desktop = dedent('''\
            jobs:
              frontend:
                timeout-minutes: 15
                steps:
                  - run: npm test --workspace apps/desktop
              rust:
                timeout-minutes: 30
                steps:
                  - run: cargo nextest run --workspace --manifest-path apps/desktop/src-tauri/Cargo.toml
              msrv:
                timeout-minutes: 20
                steps:
                  - run: cargo +1.97 check --locked --workspace --manifest-path apps/desktop/src-tauri/Cargo.toml --all-targets
            ''')
        self.assertEqual(
            check_workflow(
                valid_desktop,
                require_test_runners=False,
                require_desktop_test_runners=True,
            ),
            [],
        )

        missing_nextest = dedent('''\
            jobs:
              frontend:
                timeout-minutes: 15
                steps:
                  - run: npm test --workspace apps/desktop
            ''')
        errors = check_workflow(
            missing_nextest,
            require_test_runners=False,
            require_desktop_test_runners=True,
        )
        self.assertEqual(len(errors), 1, errors)
        self.assertIn("apps/desktop/src-tauri/Cargo.toml", errors[0])

        root_only_nextest = valid_desktop.replace(
            "cargo nextest run --workspace --manifest-path apps/desktop/src-tauri/Cargo.toml",
            "cargo nextest run --workspace",
        )
        errors = check_workflow(
            root_only_nextest,
            require_test_runners=False,
            require_desktop_test_runners=True,
        )
        self.assertEqual(len(errors), 1, errors)
        self.assertIn("apps/desktop/src-tauri/Cargo.toml", errors[0])

        forbidden_cargo_test = valid_desktop.replace(
            "cargo nextest run --workspace --manifest-path apps/desktop/src-tauri/Cargo.toml",
            "cargo test --workspace --manifest-path apps/desktop/src-tauri/Cargo.toml",
        )
        errors = check_workflow(
            forbidden_cargo_test,
            require_test_runners=False,
            require_desktop_test_runners=True,
        )
        self.assertEqual(len(errors), 2, errors)
        self.assertTrue(any("cargo test --workspace" in error for error in errors), errors)
        self.assertTrue(any("apps/desktop/src-tauri/Cargo.toml" in error for error in errors), errors)

    def test_repository_workflows_including_release_desktop_pass_main_policy_check(self) -> None:
        from pathlib import Path
        from unittest.mock import patch
        import check_workflow_tests

        repo_root = Path(__file__).resolve().parents[2]
        release_desktop = repo_root / ".github/workflows/release-desktop.yml"
        self.assertTrue(
            release_desktop.is_file(),
            "release-desktop.yml must exist and be checked by check_workflow_tests.py",
        )
        self.assertEqual(check_workflow_tests.main(), 0)

        original_read_text = Path.read_text

        def stripped_desktop_nextest(path_self: Path, *args, **kwargs) -> str:
            text = original_read_text(path_self, *args, **kwargs)
            if path_self == release_desktop:
                return "\n".join(
                    line for line in text.splitlines() if "cargo nextest run" not in line
                )
            return text

        with patch.object(Path, "read_text", stripped_desktop_nextest):
            self.assertEqual(check_workflow_tests.main(), 1)


class ShellTest(unittest.TestCase):
    def test_only_discovery_and_doctests_may_use_cargo_test(self) -> None:
        text = dedent('''\
            cargo test -p minase --lib -- --list --format terse | sort
            cargo test --workspace --doc
            cargo nextest run -p minase --lib -- --exact foo
            ''')
        self.assertEqual(check_shell(text, require_nextest=True), [])

    def test_listing_does_not_count_as_execution(self) -> None:
        errors = check_shell('cargo test -- --list', require_nextest=True)
        self.assertEqual(len(errors), 1, errors)
        self.assertIn("cargo nextest run", errors[0])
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
