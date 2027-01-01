#!/usr/bin/env python3
"""Tests for the CI and release test policy checker."""

import unittest
from textwrap import dedent

from check_workflow_tests import RustTestTarget, check_nextest_config, check_shell, check_workflow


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
                rust_target=None,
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
            rust_target=None,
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
            rust_target=None,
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
            rust_target=None,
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
                rust_target=RustTestTarget.DESKTOP,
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
            rust_target=RustTestTarget.DESKTOP,
        )
        self.assertEqual(len(errors), 1, errors)
        self.assertIn("apps/desktop/src-tauri/Cargo.toml", errors[0])

        root_only_nextest = valid_desktop.replace(
            "cargo nextest run --workspace --manifest-path apps/desktop/src-tauri/Cargo.toml",
            "cargo nextest run --workspace",
        )
        errors = check_workflow(
            root_only_nextest,
            rust_target=RustTestTarget.DESKTOP,
        )
        self.assertEqual(len(errors), 1, errors)
        self.assertIn("apps/desktop/src-tauri/Cargo.toml", errors[0])

        forbidden_cargo_test = valid_desktop.replace(
            "cargo nextest run --workspace --manifest-path apps/desktop/src-tauri/Cargo.toml",
            "cargo test --workspace --manifest-path apps/desktop/src-tauri/Cargo.toml",
        )
        errors = check_workflow(
            forbidden_cargo_test,
            rust_target=RustTestTarget.DESKTOP,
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


class WasmWorkflowTest(unittest.TestCase):
    def check_build(self, text: str) -> list[str]:
        return check_workflow(text, rust_target=RustTestTarget.WASM)

    def test_step_working_directory_selects_wasm_workspace(self) -> None:
        self.assertEqual(self.check_build(dedent('''\
            jobs:
              build:
                timeout-minutes: 35
                defaults:
                  run:
                    working-directory: .
                steps:
                  - run: cargo nextest run --locked --workspace
                    working-directory: 'apps/wasm'
            ''')), [])

    def test_explicit_manifest_path_is_relative_to_working_directory(self) -> None:
        for directory, manifest in (
            (".", "--manifest-path apps/wasm/Cargo.toml"),
            ("apps", "--manifest-path=wasm/Cargo.toml"),
        ):
            with self.subTest(directory=directory, manifest=manifest):
                self.assertEqual(self.check_build(dedent(f'''\
                    jobs:
                      build:
                        timeout-minutes: 35
                        steps:
                          - working-directory: {directory}
                            run: cargo nextest run --locked --workspace {manifest}
                    ''')), [])

    def test_other_workspaces_and_package_only_tests_do_not_count(self) -> None:
        for directory, arguments in (
            (".", "--workspace"),
            ("apps/desktop/src-tauri", "--workspace"),
            ("apps/wasm", "-p minase-wasm-rules"),
            ("apps/wasm", "--workspace --manifest-path ../../Cargo.toml"),
            ("apps/wasm", "--workspace --manifest-path apps/wasm/Cargo.toml"),
            (".", "--workspace -- --manifest-path apps/wasm/Cargo.toml"),
            ("apps/wasm", "--workspace --manifest-path"),
            ("apps/wasm", '--workspace --manifest-path ""'),
            ("apps/wasm", "--workspace --manifest-path="),
            ("apps/wasm", "--workspace --manifest-path Cargo.toml --manifest-path=Cargo.toml"),
        ):
            with self.subTest(directory=directory, arguments=arguments):
                errors = self.check_build(dedent(f'''\
                    jobs:
                      build:
                        timeout-minutes: 35
                        steps:
                          - working-directory: {directory}
                            run: cargo nextest run --locked {arguments}
                    '''))
                self.assertEqual(len(errors), 1, errors)
                self.assertIn("apps/wasm/Cargo.toml", errors[0])

    def test_job_defaults_override_workflow_working_directory(self) -> None:
        self.assertEqual(self.check_build(dedent('''\
            defaults:
              run:
                working-directory: .
            jobs:
              build:
                timeout-minutes: 35
                defaults:
                  run:
                    working-directory: ./apps/wasm/
                steps:
                  - run: cargo nextest run --locked --workspace
            ''')), [])

    def test_workflow_default_applies_when_job_has_no_working_directory(self) -> None:
        self.assertEqual(self.check_build(dedent('''\
            defaults:
              run:
                working-directory: apps/wasm
            jobs:
              build:
                timeout-minutes: 35
                defaults:
                  run:
                    shell: bash
                steps:
                  - run: cargo nextest run --locked --workspace
            ''')), [])

    def test_only_valid_working_directory_scopes_select_a_workspace(self) -> None:
        for fixture in (
            '''
            working-directory: apps/wasm
            jobs:
              build:
                timeout-minutes: 35
                steps:
                  - run: cargo nextest run --locked --workspace
            ''',
            '''
            jobs:
              build:
                working-directory: apps/wasm
                timeout-minutes: 35
                steps:
                  - run: cargo nextest run --locked --workspace
            ''',
            '''
            jobs:
              build:
                timeout-minutes: 35
                steps:
                  - run: cargo nextest run --locked --workspace
                    defaults:
                      run:
                        working-directory: apps/wasm
            ''',
        ):
            with self.subTest(fixture=fixture):
                errors = self.check_build(dedent(fixture))
                self.assertEqual(len(errors), 1, errors)
                self.assertIn("apps/wasm/Cargo.toml", errors[0])

    def test_workspace_is_not_counted_in_a_step_that_changes_directory(self) -> None:
        for command in (
            "cd ../.. && cargo nextest run --locked --workspace",
            "cargo nextest run --locked --workspace; cd ../..",
        ):
            with self.subTest(command=command):
                errors = self.check_build(dedent(f'''\
                    jobs:
                      build:
                        timeout-minutes: 35
                        steps:
                          - working-directory: apps/wasm
                            run: {command}
                    '''))
                self.assertEqual(len(errors), 1, errors)
                self.assertIn("apps/wasm/Cargo.toml", errors[0])

    def test_wasm_nextest_must_use_locked_cargo_dependencies(self) -> None:
        for command in (
            "cargo nextest run --workspace",
            "cargo nextest run --workspace -- --locked",
        ):
            with self.subTest(command=command):
                errors = self.check_build(dedent(f'''\
                    jobs:
                      build:
                        timeout-minutes: 35
                        steps:
                          - working-directory: apps/wasm
                            run: {command}
                    '''))
                self.assertEqual(len(errors), 1, errors)
                self.assertIn("cargo nextest run --locked --workspace", errors[0])

    def test_wasm_nextest_job_requires_positive_timeout(self) -> None:
        for timeout in ("", "timeout-minutes: 0", "timeout-minutes: -1"):
            with self.subTest(timeout=timeout):
                errors = self.check_build(dedent(f'''\
                    jobs:
                      build:
                        {timeout}
                        steps:
                          - working-directory: apps/wasm
                            run: cargo nextest run --locked --workspace
                    '''))
                self.assertEqual(len(errors), 1, errors)
                self.assertIn("job build must set a positive timeout-minutes", errors[0])

    def test_wasm_job_rejects_cargo_test_other_than_doctests(self) -> None:
        text = dedent('''\
            jobs:
              build:
                timeout-minutes: 35
                steps:
                  - working-directory: apps/wasm
                    run: |
                      cargo nextest run --locked --workspace
                      cargo test --workspace --doc
                      cargo test --workspace
            ''')
        errors = self.check_build(text)
        self.assertEqual(len(errors), 1, errors)
        self.assertIn("cargo test --workspace:", errors[0])

    def test_main_rejects_missing_wasm_workflow_calls_or_nextest_config(self) -> None:
        from contextlib import redirect_stdout
        from io import StringIO
        from pathlib import Path
        from unittest.mock import patch
        import check_workflow_tests

        root = Path(__file__).resolve().parents[2]
        read_text = Path.read_text
        for file, remove, diagnostic in (
            (".github/workflows/ci-wasm.yml", "_wasm-build.yml", "no job calls reusable workflow"),
            (".github/workflows/deploy-wasm.yml", "_wasm-build.yml", "no job calls reusable workflow"),
            (".github/workflows/_wasm-build.yml", "cargo nextest run", "apps/wasm/Cargo.toml"),
            ("apps/wasm/.config/nextest.toml", "slow-timeout", 'period = "60s" and terminate-after = 2'),
        ):
            with self.subTest(file=file):
                def changed(path: Path, *args, **kwargs) -> str:
                    text = read_text(path, *args, **kwargs)
                    if path == root / file:
                        return "\n".join(line for line in text.splitlines() if remove not in line)
                    return text

                output = StringIO()
                with patch.object(Path, "read_text", changed), redirect_stdout(output):
                    self.assertEqual(check_workflow_tests.main(), 1)
                self.assertRegex(output.getvalue(), rf"(?m)^{file}: .*{diagnostic}")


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
