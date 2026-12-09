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


def shell_commands(text: str) -> Iterator[list[str]]:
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
            yield from shell_command(words)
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
    yield from shell_command(words)


def shell_command(words: list[str]) -> Iterator[list[str]]:
    start = 0
    while start < len(words) and (
        words[start] in {"if", "then", "elif", "else", "do", "!", "command", "exec"}
        or re.match(r"\w+=", words[start])
    ):
        start += 1
    if start < len(words):
        yield words[start:]


def check_commands(scripts: Iterator[str]) -> tuple[set[str], list[str]]:
    runners = set()
    errors = []
    for script in scripts:
        for command in shell_commands(script):
            if command[0] in {"scripts/ci/run_feature_only_tests.sh", "./scripts/ci/run_feature_only_tests.sh"}:
                runners.add("scripts/ci/run_feature_only_tests.sh")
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


def check_workflow(text: str) -> list[str]:
    # The workflows use block mappings and a block sequence of steps.
    lines = [line for line in text.splitlines() if line.strip() and not line.lstrip().startswith("#")]
    jobs = next((block for key, _, block in fields(lines) if key == "jobs"), [])
    errors = []
    runners = set()
    for job, _, block in fields(jobs):
        properties = {key: (value, nested) for key, value, nested in fields(block)}
        timeout = properties.get("timeout-minutes")
        if timeout is None or not re.fullmatch(r"[1-9][0-9]*(?:\s+#.*)?", timeout[0]):
            errors.append(f"job {job} must set a positive timeout-minutes")
        if "steps" in properties:
            job_runners, violations = check_commands(run_steps(properties["steps"][1]))
            runners.update(job_runners)
            errors.extend(violations)
    for required in ("cargo nextest run --workspace", "scripts/ci/run_feature_only_tests.sh"):
        if required not in runners:
            errors.append(f"no step runs {required}")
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
    checks = [
        (root / ".github/workflows/ci.yml", check_workflow),
        (root / ".github/workflows/release.yml", check_workflow),
        (root / ".config/nextest.toml", check_nextest_config),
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
