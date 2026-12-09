#!/usr/bin/env python3
"""Measure exact test selections, with an untraced and a traced run per test."""

import argparse
import csv
from decimal import Decimal
from pathlib import Path
import re
import subprocess
import sys
from tempfile import TemporaryDirectory
import os


TARGETS = ("scope", "candidate", "crate", "target", "features", "test")
RESULT = (*TARGETS, "max_rss_mb", "elapsed_s", "processes", "threads", "file_creates", "status", "reason")
CALLS = "clone,clone3,fork,vfork,openat"
PASS_RUST = "test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured;"
PASS_PYTHON = r"(?m)^Ran 1 test in [^\n]+\n\nOK$"
TRACE_LINE = re.compile(r"^(\d+)\s+(.*)$")
RESUMED = re.compile(r"^<\.\.\. (\w+) resumed>(.*)$")
SUCCESS = re.compile(r"^(clone3?|fork|vfork|openat)\((.*)\)\s+=\s+(\d+)(?:\s|$)")
TIME = re.compile(r"(?m)^\s*Elapsed \(wall clock\) time \(h:mm:ss or m:ss\): ([0-9:.]+)$")
RSS = re.compile(r"(?m)^\s*Maximum resident set size \(kbytes\): (\d+)$")
PY_LIST = """
import importlib, sys, unittest
module = importlib.import_module(sys.argv[1])
for case_group in unittest.defaultTestLoader.loadTestsFromModule(module):
    for case in case_group:
        if isinstance(case, unittest.loader._FailedTest):
            raise RuntimeError(case.id())
        print(case.id())
"""


def run(command, cwd, env):
    return subprocess.run(command, cwd=cwd, env=env, stdout=subprocess.PIPE,
                          stderr=subprocess.STDOUT, encoding="utf-8", errors="replace")


def bind(specs):
    bindings = {}
    for spec in specs:
        key, sep, value = spec.partition("=")
        key = tuple(key.split("/"))
        if len(key) != 3 or not sep or key in bindings:
            raise ValueError(f"invalid or duplicate binding: {spec}")
        bindings[key] = Path(value).resolve(strict=True)
    return bindings


def listed(base, path, cwd, env):
    if base[0] == "python":
        command = [sys.executable, "-B", "-c", PY_LIST, path.stem]
    else:
        command = [str(path), "--list"]
    result = run(["nice", "-n", "10", *command], cwd, env)
    if result.returncode:
        raise RuntimeError(f"listing {path} exited {result.returncode}: {result.stdout.strip()}")
    if base[0] == "python":
        return set(result.stdout.splitlines())
    return {line.removesuffix(": test") for line in result.stdout.splitlines() if line.endswith(": test")}


def trace_counts(path):
    pending = {}
    processes = threads = files = 0
    with path.open(encoding="utf-8", errors="replace") as stream:
        for line in stream:
            event = TRACE_LINE.match(line.rstrip("\n"))
            if not event:
                continue
            pid, text = event.groups()
            resume = RESUMED.match(text)
            if resume:
                name, tail = resume.groups()
                prefix = pending.pop(pid, None)
                if prefix is None or not prefix.startswith(name + "("):
                    raise ValueError(f"unpaired continuation in trace: {line.strip()}")
                text = prefix + tail
            elif text.endswith("<unfinished ...>"):
                pending[pid] = text.removesuffix("<unfinished ...>")
                continue
            match = SUCCESS.match(text)
            if not match:
                continue
            syscall, args, value = match.groups()
            if syscall == "openat":
                # A pathname may contain O_CREAT or commas; match the flags argument only.
                flags = re.match(r'^[^,]+, "(?:[^"\\]|\\.)*"(?:\.\.\.)?, ([^,]+)', args)
                if flags and "O_CREAT" in flags[1].split("|"):
                    files += 1
            elif int(value) > 0:
                if re.search(r"\bCLONE_THREAD\b", args):
                    threads += 1
                else:
                    processes += 1
    return processes, threads, files


def timed_metrics(path):
    text = path.read_text()
    clock = TIME.search(text)
    resident = RSS.search(text)
    if not clock or not resident:
        raise ValueError("GNU time output lacks elapsed time or maximum RSS")
    elapsed = Decimal(0)
    for part in clock[1].split(":"):
        elapsed = 60 * elapsed + Decimal(part)
    return f"{Decimal(resident[1]) / 1024:.3f}", f"{elapsed:.2f}"


def measure_one(base, test, path, cwd, env, tracer, logs, index):
    if base[0] == "python":
        command = [sys.executable, "-B", "-m", "unittest", "-v", test]
        passed = lambda output: re.search(PASS_PYTHON, output) is not None
    else:
        command = [str(path), "--exact", "--test-threads=1", test]
        passed = lambda output: PASS_RUST in output
    # Lower priority before launching either wrapper, so strace starts at the
    # same priority but does not trace nice or the GNU time subprocess.
    nice = ["nice", "-n", "10"]
    with TemporaryDirectory(dir=logs) as scratch:
        clock = Path(scratch) / "time"
        trace = Path(scratch) / "strace"
        metrics = ["NA"] * 5
        errors = []
        timed = run([*nice, "/usr/bin/time", "-v", "-o", str(clock), *command], cwd, env)
        try:
            metrics[:2] = timed_metrics(clock)
        except (OSError, ValueError) as error:
            errors.append(str(error))
        traced = run([*nice, str(tracer), "-f", "-e", f"trace={CALLS}", "-o", str(trace), *command], cwd, env)
        try:
            if traced.returncode == 1 and traced.stdout.startswith("strace:"):
                raise ValueError(traced.stdout.strip())
            metrics[2:] = trace_counts(trace)
        except (OSError, ValueError) as error:
            errors.append(str(error))
        for mode, result in [("time", timed), ("strace", traced)]:
            if result.returncode or not passed(result.stdout):
                log = logs / f"{index:03d}-{mode}.log"
                log.write_text(result.stdout)
                errors.append(f"{mode}: exit {result.returncode}, expected 1 passed ({log.name})")
    return (*metrics, "失敗" if errors else "成功", "; ".join(errors) if errors else "-")


def main():
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("--targets", required=True, type=Path)
    ap.add_argument("--source-root", required=True, type=Path)
    ap.add_argument("--strace", required=True, type=Path)
    ap.add_argument("--output", required=True, type=Path)
    ap.add_argument("--binary", action="append", default=[], metavar="CRATE/TARGET/FEATURES=PATH")
    args = ap.parse_args()
    paths = bind(args.binary)
    with args.targets.open(encoding="utf-8", newline="") as stream:
        reader = csv.DictReader(stream, delimiter="\t")
        if tuple(reader.fieldnames or ()) != TARGETS:
            ap.error(f"expected TSV columns {TARGETS!r}")
        rows = list(reader)
    root = args.source_root.resolve(strict=True)
    tracer = args.strace.resolve(strict=True)
    output = args.output.resolve()
    logs = output.with_suffix(".logs")
    logs.mkdir(parents=True, exist_ok=True)
    env = {**os.environ, "LC_ALL": "C", "PYTHONDONTWRITEBYTECODE": "1", "RUST_TEST_THREADS": "1"}
    # Measure the full harness entry point; this variable selects a helper-only path.
    env.pop("MINASE_TUNING_TEST_CHILD", None)
    env.pop("RUST_TEST_NOCAPTURE", None)
    with TemporaryDirectory(dir=logs) as tmp:
        env["TMPDIR"] = tmp
        results = {}
        inventories = {}
        start = subprocess.check_output(["uptime"], env=env, text=True).strip()
        try:
            with output.open("w", encoding="utf-8", newline="") as stream:
                writer = csv.writer(stream, delimiter="\t", lineterminator="\n")
                writer.writerow(RESULT)
                for idx, row in enumerate(rows, 1):
                    _, candidate, crate, target, features, test = tuple(row[key] for key in TARGETS)
                    base = crate, target, features
                    key = (*base, test)
                    if key not in results:
                        path = paths.get(base)
                        if path is None:
                            ap.error(f"required binding --binary {'/'.join(base)}=PATH")
                        cwd = path.parent if crate == "python" else root / "crates" / crate
                        if base not in inventories:
                            inventories[base] = listed(base, path, cwd, env)
                        if test not in inventories[base]:
                            results[key] = ("NA",) * 5 + ("テストなし", "対象バイナリの一覧に完全名なし")
                        else:
                            results[key] = measure_one(base, test, path, cwd, env, tracer, logs, idx)
                        print(candidate, test, *results[key], sep="\t", flush=True)
                    writer.writerow((*[row[k] for k in TARGETS], *results[key]))
                    stream.flush()
        finally:
            end = subprocess.check_output(["uptime"], env=env, text=True).strip()
            output.with_suffix(".uptime").write_text(f"start\t{start}\nend\t{end}\n", encoding="utf-8")
    return int(any(result[-2] == "失敗" for result in results.values()))


if __name__ == "__main__":
    sys.exit(main())
