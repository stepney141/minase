#!/usr/bin/env python3
"""Run each selected, fully qualified unittest with at most one mutation applied."""
import argparse
from contextlib import contextmanager
import difflib
import fcntl
import json
import os
from pathlib import Path
import re
import shlex
import signal
import subprocess
import time

from cases import CASES, CONTROLS

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[3]
BASE = 'e473d33598004e6c7a6b712c8da182543a5bf01c'
ZERO = ROOT / 'tools/train/zero'
MEASURE = ROOT / 'docs/measurements/alphazero-inference-transfer'
NICE = ['nice', '-n', '10']
ENV = {**os.environ, 'CUDA_VISIBLE_DEVICES': '', 'PYTHONDONTWRITEBYTECODE': '1',
       'OMP_NUM_THREADS': '1', 'MKL_NUM_THREADS': '1'}


def git(*args):
    return subprocess.check_output(['git', *args], cwd=ROOT, text=True)


def make_patch(case):
    path = case.path
    before = git('show', f'{BASE}:{path}')
    if before.count(case.old) != 1:
        raise ValueError(f'{case.id}: replacement must match exactly once in {path}')
    after = before.replace(case.old, case.new, 1)
    compile(after, path, 'exec')
    patch = HERE / 'patches' / f'{case.id}.patch'
    patch.write_text(f'diff --git a/{path} b/{path}\n' + ''.join(difflib.unified_diff(
        before.splitlines(True), after.splitlines(True), fromfile=f'a/{path}', tofile=f'b/{path}',
    )))
    return patch


@contextmanager
def applied(case, patch):
    git('diff', '--exit-code', 'HEAD', '--', case.path)
    git('apply', '--check', str(patch))
    git('apply', str(patch))
    try:
        yield
    finally:
        git('apply', '-R', str(patch))
        git('diff', '--exit-code', 'HEAD', '--', case.path)


def run_test(test, log):
    if test.startswith('test_measure_generation.'):
        cwd, python = MEASURE, 'python3'
    else:
        cwd, python = ZERO, str(ZERO / '.venv/bin/python')
    command = [*NICE, python, '-m', 'unittest', '-v', test]
    log.write(f'\n$ (cd {cwd.relative_to(ROOT)} && CUDA_VISIBLE_DEVICES= {shlex.join(command)})\n')
    log.flush()
    started = time.monotonic()
    result = subprocess.run(command, cwd=cwd, env=ENV, stdout=subprocess.PIPE,
                            stderr=subprocess.STDOUT, text=True)
    log.write(result.stdout)
    log.write(f'exit={result.returncode} wall={time.monotonic() - started:.3f}s\n')
    log.flush()
    if (not re.search(r'^Ran 1 test in ', result.stdout, re.M) or
            re.search(r'_FailedTest|SyntaxError|TimeoutExpired|subprocess.Timeout|^OK \(skipped=', result.stdout, re.M)):
        status = 'unusable'
    elif result.returncode == 0 and re.search(r'^OK$', result.stdout, re.M):
        status = 'pass'
    else:
        status = 'fail'
    return status


def run(ident, tests, patch=None):
    with (HERE / 'logs' / f'{ident}.log').open('w') as log:
        log.write(f'base={BASE}; HEAD={git("rev-parse", "HEAD").strip()}; patch={patch.name if patch else "none"}\n')
        outcome = {test: run_test(test, log) for test in tests}
        log.write(json.dumps(outcome) + '\n')
    print(ident, ' '.join(f'{test}: {status}' for test, status in outcome.items()), flush=True)
    return all(value == 'pass' for value in outcome.values())


def stop(signum, _frame):
    raise SystemExit(128 + signum)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    group = parser.add_mutually_exclusive_group()
    group.add_argument('--control', action='store_true', help='run only unmutated controls')
    group.add_argument('--prepare', action='store_true', help='write patches without running tests')
    parser.add_argument('ids', nargs='+', help='candidate or mutation IDs (exact or prefix)')
    args = parser.parse_args()
    cases = [case for case in CASES if any(case.id.startswith(i) for i in args.ids)]
    if not cases or any(not any(case.id.startswith(i) for case in cases) for i in args.ids):
        parser.error('unknown candidate or mutation ID')
    if git('diff', '--name-only', BASE, '--', 'Cargo.toml', 'Cargo.lock', 'crates',
           'tools/train/zero', 'docs/measurements/alphazero-inference-transfer',
           'docs/measurements/alphazero-multi-gpu'):
        parser.error(f'the zero sources, tests and dependencies must match {BASE}')
    for sig in (signal.SIGINT, signal.SIGTERM, signal.SIGHUP):
        signal.signal(sig, stop)
    (HERE / 'patches').mkdir(exist_ok=True)
    (HERE / 'logs').mkdir(exist_ok=True)
    with (HERE / '.lock').open('a') as lock:
        fcntl.flock(lock, fcntl.LOCK_EX | fcntl.LOCK_NB)
        if args.control:
            candidates = sorted({case.id.split('-')[0] for case in cases})
            passed = True
            for candidate in candidates:
                tests = tuple(dict.fromkeys([*CONTROLS[candidate], *(
                    test for case in cases if case.id.startswith(candidate) for test in case.tests
                )]))
                passed = run(f'control-{candidate}', tests) and passed
            return 0 if passed else 1
        for case in cases:
            patch = make_patch(case)
            if not args.prepare:
                with applied(case, patch):
                    run(case.id, case.tests, patch)
    return 0


if __name__ == '__main__':
    raise SystemExit(main())
