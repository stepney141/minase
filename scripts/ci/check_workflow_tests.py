#!/usr/bin/env python3
"""Check the time limits and Rust test commands used by CI and release."""

from __future__ import annotations

import re
import shlex
import tomllib
from collections.abc import Iterator
from pathlib import Path
from textwrap import dedent


# Shell commands in these files are written literally, not assembled with eval.
# Tokenize quoted words before interpreting newlines, comments, or operators.
SHELL_TOKEN = re.compile(
    r"(?P<newline>\n)|[ \t\r]+|#[^\n]*"
    r"|(?P<heredoc><<-?(?!<))|(?P<redirect><<<|[<>]+)"
    r"|(?P<separator>[;&|()]+)"
    r"""|(?P<word>(?:'[^']*'|"(?:[^"\\]|\\.)*"|\\.|[^\s'"\\;&|()<>])+)""",
    re.DOTALL,
)


def skip_heredoc(text: str, start: int, delimiter: str, strip_tabs: bool) -> int:
    while start < len(text):
        end = text.find("\n", start)
        if end == -1:
            end = len(text)
        line = text[start:end]
        start = min(end + 1, len(text))
        if (line.lstrip("\t") if strip_tabs else line) == delimiter:
            return start
    raise ValueError(f"unterminated here-document: {delimiter}")


def _shell_commands_with_env(text: str) -> Iterator[tuple[dict[str, str], list[str]]]:
    words = []
    heredocs = []
    heredoc_operator = None
    start = 0
    while start < len(text):
        token = SHELL_TOKEN.match(text, start)
        if token is None:
            raise ValueError("unterminated shell word")
        start = token.end()
        kind = token.lastgroup
        if kind in {"newline", "separator"}:
            yield from shell_command_with_env(words)
            words.clear()
            if kind == "newline":
                for delimiter, strip_tabs in heredocs:
                    start = skip_heredoc(text, start, delimiter, strip_tabs)
                heredocs.clear()
        elif kind == "heredoc":
            heredoc_operator = token[0]
        elif kind == "word":
            for word in shlex.split(token[0].replace("\\\n", "")):
                if heredoc_operator is not None:
                    heredocs.append((word, heredoc_operator == "<<-"))
                    heredoc_operator = None
                else:
                    words.append(word)
    yield from shell_command_with_env(words)


def shell_commands(text: str) -> Iterator[list[str]]:
    for _, cmd in _shell_commands_with_env(text):
        yield cmd


def shell_command_with_env(words: list[str]) -> Iterator[tuple[dict[str, str], list[str]]]:
    start = 0
    env_vars: dict[str, str] = {}
    while start < len(words):
        word = words[start]
        if word in {"if", "then", "elif", "else", "do", "!", "command", "exec"}:
            start += 1
        elif re.match(r"\w+=", word):
            k, _, v = word.partition("=")
            env_vars[k] = v
            start += 1
        else:
            break
    if start < len(words):
        yield env_vars, words[start:]


def shell_command(words: list[str]) -> Iterator[list[str]]:
    for _, cmd in _shell_commands_with_env(words):
        yield cmd


def check_commands(scripts: Iterator[str]) -> tuple[set[str], list[str]]:
    runners = set()
    errors = []
    saw_minase_bin_build = False
    for script in scripts:
        for env_vars, command in _shell_commands_with_env(script):
            if command[0] in {"scripts/ci/run_feature_only_tests.sh", "./scripts/ci/run_feature_only_tests.sh"}:
                runners.add("scripts/ci/run_feature_only_tests.sh")
            if command[:3] == ["python3", "tools/lishogi-bot/tests/strict_run.py", "unit"]:
                runners.add("python3 tools/lishogi-bot/tests/strict_run.py unit")
            if command == ["cargo", "build", "--locked", "-p", "minase", "--bin", "minase"]:
                saw_minase_bin_build = True
            if command[:3] == ["python3", "tools/lishogi-bot/tests/strict_run.py", "integration"]:
                if saw_minase_bin_build and "MINASE_BIN" in env_vars and "MINASE_TEST_NET" in env_vars:
                    runners.add("python3 tools/lishogi-bot/tests/strict_run.py integration")
            if command[0] != "cargo":
                continue
            args = command[1:]
            if args and args[0].startswith("+"):
                args = args[1:]
            if args[:2] == ["nextest", "run"]:
                runners.add("cargo nextest run")
                cargo_args = args[:args.index("--")] if "--" in args else args
                if "--workspace" in cargo_args[2:]:
                    runners.add("cargo nextest run --workspace")
                    manifest = "apps/desktop/src-tauri/Cargo.toml"
                    if any(
                        arg == f"--manifest-path={manifest}"
                        or (arg == "--manifest-path" and cargo_args[index + 1:index + 2] == [manifest])
                        for index, arg in enumerate(cargo_args[2:], start=2)
                    ):
                        runners.add(f"cargo nextest run --workspace --manifest-path {manifest}")
            if args[:1] == ["test"]:
                separator = args.index("--") if "--" in args else len(args)
                if "--doc" not in args[1:separator] and "--list" not in args[separator + 1:]:
                    errors.append(f"cargo {' '.join(args)}: use cargo nextest run for non-doctest execution")
    return runners, errors


def fields(lines: list[str]) -> Iterator[tuple[str, str, list[str]]]:
    """Read the direct fields of an indented block mapping, not nested keys."""
    if not lines:
        return
    indent = min(len(line) - len(line.lstrip()) for line in lines)
    starts = [i for i, line in enumerate(lines) if not line[indent:indent + 1].isspace()]
    for start, end in zip(starts, [*starts[1:], len(lines)]):
        key, sep, value = lines[start].strip().partition(":")
        if sep:
            yield key, value.strip(), lines[start + 1:end]


def run_steps(lines: list[str]) -> Iterator[str]:
    if not lines:
        return
    indent = len(lines[0]) - len(lines[0].lstrip())
    starts = [i for i, line in enumerate(lines) if line.startswith(" " * indent + "- ")]
    for start, end in zip(starts, [*starts[1:], len(lines)]):
        step = lines[start:end]
        for key, value, block in fields([" " * (indent + 2) + step[0][indent + 2:], *step[1:]]):
            if key == "run":
                if value.startswith("|"):
                    yield dedent("\n".join(block))
                elif value.startswith(">"):
                    yield " ".join(line.strip() for line in block)
                else:
                    if value[:1] in {"'", '"'} and value[-1:] == value[:1]:
                        value = value[1:-1]
                    yield value


def _strip_quotes(value: str) -> str:
    if len(value) >= 2 and value[0] in {"'", '"'} and value[-1] == value[0]:
        return value[1:-1]
    return value


def check_workflow(
    text: str,
    *,
    require_lishogi_bot_tests: bool = False,
    require_test_runners: bool = True,
    require_desktop_test_runners: bool = False,
    required_reusable_workflows: tuple[str, ...] = (),
) -> list[str]:
    # The workflows use block mappings and a block sequence of steps.
    lines = [line for line in text.splitlines() if line.strip() and not line.lstrip().startswith("#")]
    jobs = next((block for key, _, block in fields(lines) if key == "jobs"), [])
    errors = []
    runners = set()
    called_workflows = set()
    for job, _, block in fields(jobs):
        properties = {key: (value, nested) for key, value, nested in fields(block)}
        uses = properties.get("uses")
        if uses is not None:
            if "steps" in properties:
                errors.append(f"job {job} cannot specify both uses and steps")
            called_workflows.add(_strip_quotes(uses[0]))
            continue
        timeout = properties.get("timeout-minutes")
        if timeout is None or not re.fullmatch(r"[1-9][0-9]*(?:\s+#.*)?", timeout[0]):
            errors.append(f"job {job} must set a positive timeout-minutes")
        if "steps" in properties:
            job_runners, violations = check_commands(run_steps(properties["steps"][1]))
            runners.update(job_runners)
            errors.extend(violations)
    required_runners: list[str] = []
    if require_desktop_test_runners:
        required_runners.append("cargo nextest run --workspace --manifest-path apps/desktop/src-tauri/Cargo.toml")
    elif require_test_runners:
        required_runners.extend((
            "cargo nextest run --workspace",
            "scripts/ci/run_feature_only_tests.sh",
        ))
    if require_lishogi_bot_tests:
        required_runners.extend((
            "python3 tools/lishogi-bot/tests/strict_run.py unit",
            "python3 tools/lishogi-bot/tests/strict_run.py integration",
        ))
    for required in required_runners:
        if required not in runners:
            errors.append(f"no step runs {required}")
    for reusable in required_reusable_workflows:
        if reusable not in called_workflows:
            errors.append(f"no job calls reusable workflow {reusable}")
    return errors


def check_shell(text: str, *, require_nextest: bool) -> list[str]:
    runners, errors = check_commands(iter([text]))
    if require_nextest and "cargo nextest run" not in runners:
        errors.append("script does not run cargo nextest run")
    return errors


def check_nextest_config(text: str) -> list[str]:
    config = tomllib.loads(text)
    try:
        timeout = config["profile"]["default"]["slow-timeout"]
    except (KeyError, TypeError):
        timeout = None
    if (
        not isinstance(timeout, dict)
        or timeout.get("period") != "60s"
        or type(timeout.get("terminate-after")) is not int
        or timeout["terminate-after"] != 2
    ):
        return ['[profile.default] must set slow-timeout period = "60s" and terminate-after = 2']
    return []


def main() -> int:
    root = Path(__file__).resolve().parents[2]
    ci = root / "scripts/ci"
    feature_runner = ci / "run_feature_only_tests.sh"
    verify_workflow = "./.github/workflows/_release-verify.yml"
    checks = [
        (
            root / ".github/workflows/ci.yml",
            lambda text: check_workflow(text, require_lishogi_bot_tests=True),
        ),
        (root / ".github/workflows/_release-verify.yml", check_workflow),
        (
            root / ".github/workflows/release-minase.yml",
            lambda text: check_workflow(
                text,
                require_test_runners=False,
                required_reusable_workflows=(verify_workflow,),
            ),
        ),
        (
            root / ".github/workflows/release-minase-core.yml",
            lambda text: check_workflow(
                text,
                require_test_runners=False,
                required_reusable_workflows=(verify_workflow,),
            ),
        ),
        (root / ".config/nextest.toml", check_nextest_config),
        (
            root / ".github/workflows/ci-desktop.yml",
            lambda text: check_workflow(
                text, require_test_runners=False, require_desktop_test_runners=True
            ),
        ),
        (
            root / ".github/workflows/release-desktop.yml",
            lambda text: check_workflow(
                text, require_test_runners=False, require_desktop_test_runners=True
            ),
        ),
        (root / "apps/desktop/src-tauri/.config/nextest.toml", check_nextest_config),
    ]
    failed = False
    for path, check in checks + [
        (path, lambda text, path=path: check_shell(text, require_nextest=path == feature_runner))
        for path in sorted({feature_runner, *ci.rglob("*.sh")})
    ]:
        try:
            errors = check(path.read_text(encoding="utf-8"))
        except (OSError, ValueError) as exc:
            errors = [str(exc)]
        for error in errors:
            print(f"{path.relative_to(root)}: {error}")
            failed = True
    return int(failed)


if __name__ == "__main__":
    raise SystemExit(main())
