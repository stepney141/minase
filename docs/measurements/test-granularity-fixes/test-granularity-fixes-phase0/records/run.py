#!/usr/bin/env python3
"""Create pinned patches and apply, run, and reverse each selected mutation alone."""
import argparse
from collections import defaultdict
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

from cases import DATA

HOME = Path(__file__).resolve().parent
BASE = 'e473d33598004e6c7a6b712c8da182543a5bf01c'
ROOT = HOME.parents[3]
PYTHON_TEST = 'scripts/lishogi/test_select_validation_games.py'
TARGETS = {'lib': ['--lib'], 'bin': ['--bin', 'minase']}


def git(*args):
    return subprocess.check_output(['git', *args], cwd=ROOT, text=True)


def select(ids):
    chosen = [item for item in DATA if not ids or any(item['id'].startswith(prefix) for prefix in ids)]
    if not chosen or any(not any(item['id'].startswith(prefix) for item in chosen) for prefix in ids):
        raise SystemExit('Unknown mutation or candidate prefix')
    return chosen


def replace(source, changes):
    for old, new in changes:
        if source.count(old) != 1:
            raise ValueError(f'expected one occurrence, found {source.count(old)}: {old!r}')
        source = source.replace(old, new, 1)
    return source


def diff(path, before, after):
    return f'diff --git a/{path} b/{path}\n' + ''.join(difflib.unified_diff(
        before.splitlines(True), after.splitlines(True), fromfile=f'a/{path}', tofile=f'b/{path}',
    ))


def prepare(items):
    for item in items:
        path = item['file']
        before = git('show', f'{BASE}:{path}')
        patch = HOME / 'patches' / (item['id'] + '.patch')
        try:
            patch.write_text(diff(path, before, replace(before, item['changes'])))
        except ValueError as error:
            raise ValueError(f'{item["id"]}: {error}') from error
        git('apply', '--check', str(patch))


def stop(signum, _frame):
    raise SystemExit(128 + signum)


@contextmanager
def clean_tree():
    for signum in (signal.SIGTERM, signal.SIGINT, signal.SIGHUP):
        signal.signal(signum, stop)
    for name in ('logs', 'patches'):
        (HOME / name).mkdir(exist_ok=True)
    with (HOME / '.lock').open('a') as lock:
        fcntl.flock(lock, fcntl.LOCK_EX)
        if git('rev-parse', 'HEAD').strip() != BASE or git('status', '--short'):
            raise SystemExit('Expected the clean pinned baseline')
        yield
        if git('status', '--short'):
            raise SystemExit('Unexpected final changes')


@contextmanager
def applied(patch):
    git('apply', str(patch))
    try:
        yield
    finally:
        git('apply', '-R', str(patch))
        git('diff', '--exit-code')


def control(items):
    tests = defaultdict(set)
    for item in items:
        for target, names in item['tests'].items():
            tests[target].update(names)
    return dict(tests)


def test(tests, *, mutation=None, bundle_name='selected-build.patch'):
    result = {'status': 'error', 'failed': []}
    output = []
    env = dict(os.environ, CARGO_BUILD_JOBS='2', RUST_TEST_THREADS='2', PYTHONDONTWRITEBYTECODE='1')
    env.pop('MINASE_PHASE0_RECORDS_MUTATION', None)
    if mutation:
        env['MINASE_PHASE0_RECORDS_MUTATION'] = mutation
        output.append(f'MINASE_PHASE0_RECORDS_MUTATION={mutation}; one branch enabled in {bundle_name}')
    for target, names in tests.items():
        if target == 'python':
            cmd = ['nice', '-n', '10', 'python3', PYTHON_TEST]
        else:
            selector = TARGETS.get(target, ['--test', target])
            cmd = ['nice', '-n', '10', 'cargo', 'test', '-p', 'minase', *selector,
                   '--config', 'profile.dev.package.minase.opt-level=1',
                   '--config', 'profile.dev.package.minase.debug=0', '--',
                   '--exact', '--test-threads=2', *sorted(names)]
        output.append('$ CARGO_BUILD_JOBS=2 RUST_TEST_THREADS=2 PYTHONDONTWRITEBYTECODE=1 ' + shlex.join(cmd))
        try:
            p = subprocess.run(cmd, stdout=subprocess.PIPE, stderr=subprocess.STDOUT,
                               cwd=ROOT, env=env, text=True, timeout=300)
        except subprocess.TimeoutExpired as error:
            output.extend([(error.stdout or b'').decode(errors='replace'), 'timeout: not scored'])
            return result, output
        output.append(p.stdout)
        if target == 'python':
            found = re.findall(r'^(?:FAIL|ERROR): (\S+) \((\S+)\)(?: \([^\n]*\))?$', p.stdout, re.M)
            count = re.search(r'^Ran (\d+) tests? in ', p.stdout, re.M)
            intact = count is not None and int(count[1]) == len(names)
            failed = [qualified.replace('__main__.', '') for _, qualified in found]
            intact = intact and set(failed) <= set(names)
        else:
            found = re.findall(r'^test (\S+) \.\.\. (ok|FAILED)$', p.stdout, re.M)
            intact = sorted(name for name, _ in found) == sorted(names)
            failed = [name for name, status in found if status == 'FAILED']
        if not intact or bool(p.returncode) != bool(failed):
            output.append(f'Incomplete execution ({p.returncode}): not scored')
            return result, output
        result['failed'].extend(dict.fromkeys(failed))
    result['status'] = 'detected' if result['failed'] else 'survived'
    return result, output


def save(ident, result, output):
    destination = HOME / 'logs'
    (destination / f'{ident}.log').write_text('\n'.join(output) + '\n')
    (destination / f'{ident}.json').write_text(json.dumps(dict(result, id=ident), ensure_ascii=False) + '\n')
    print(ident, result['status'], *result['failed'], flush=True)


def baseline(items, name='control'):
    result, output = test(control(items))
    save(name, result, output)
    if result['status'] != 'survived':
        raise SystemExit(f'Unmutated control failed: see logs/{name}.log')


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('ids', nargs='*', help='mutation IDs or candidate prefixes')
    parser.add_argument('--prepare', action='store_true', help='only generate and check patches')
    parser.add_argument('--control', action='store_true', help='only run the unmutated control')
    parser.add_argument('--all', action='store_true', help='also rerun recorded results')
    args = parser.parse_args()
    items = select(args.ids)
    with clean_tree():
        prepare(items)
        if args.prepare:
            return
        baseline(items, 'control' if not args.ids else 'control-' + '-'.join(args.ids))
        if args.control:
            return
        for item in items:
            ident = item['id']
            old = HOME / 'logs' / f'{ident}.json'
            if not args.all and old.exists() and json.loads(old.read_text())['status'] != 'error':
                continue
            with applied(HOME / 'patches' / f'{ident}.patch'):
                result, output = test(item['tests'])
            save(ident, result, output)


if __name__ == '__main__':
    main()
