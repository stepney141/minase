#!/usr/bin/env python3
"""Generate each semantic patch against BASE; apply, test, and reverse it alone."""
import argparse
import difflib
import fcntl
import importlib.util
import json
import os
from pathlib import Path
import re
import signal
import subprocess
import sys

HOME = Path(__file__).resolve().parent
BASE = 'e473d33598004e6c7a6b712c8da182543a5bf01c'
ROOT = HOME.parents[3]
os.chdir(ROOT)
os.environ['CARGO_BUILD_JOBS'] = '2'
PREFIX = 'crates/minase/'
TARGETS = {'lib': ['--lib'], 'bin': ['--bin', 'minase']}


def git(*args):
    return subprocess.check_output(['git', *args], text=True)


def run(*command, **kwargs):
    return subprocess.run(command, text=True, **kwargs)


def stop(signum, _frame):
    raise SystemExit(128 + signum)


def load_manifest():
    spec = importlib.util.spec_from_file_location('cases', HOME / 'cases.py')
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


def source_path(path):
    return PREFIX + (path if path.startswith('tests/') else 'src/' + path)


def prepare(data):
    for item in data:
        patch_path = HOME / 'patches' / (item['id'] + '.patch')
        if 'na' in item:
            # A valid empty Git patch cannot encode a semantic change. Keep a non-applicable record.
            patch_path.write_text('# 適用不可: ' + item['na'] + '\n')
            continue
        path = source_path(item['file'])
        before = git('show', f'{BASE}:{path}')
        after = before
        for old, new in item['changes']:
            if after.count(old) != 1:
                raise ValueError((item['id'], path, after.count(old), old))
            after = after.replace(old, new, 1)
        diff = difflib.unified_diff(before.splitlines(True), after.splitlines(True),
                                    fromfile='a/' + path, tofile='b/' + path)
        patch_path.write_text(f'diff --git a/{path} b/{path}\n' + ''.join(diff))


def test(item):
    result = {'id': item['id'], 'failed': [], 'status': 'error'}
    if 'na' in item:
        result.update(status='na', reason=item['na'])
        return result, ['適用不可: ' + item['na']]
    output = []
    for target, names in item['tests'].items():
        selector = TARGETS.get(target, ['--test', target])
        cmd = ['nice', '-n', '10', 'cargo', 'test', '-p', 'minase', *selector,
               '--config', 'profile.dev.package.minase.opt-level=1',
               '--config', 'profile.dev.package.minase.debug=0', '--',
               '--exact', '--test-threads=2', *names]
        output.append('$ CARGO_BUILD_JOBS=2 ' + ' '.join(cmd))
        try:
            p = run(*cmd, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, timeout=240)
        except subprocess.TimeoutExpired as error:
            output.append((error.stdout or b'').decode(errors='replace'))
            output.append('timeout: not scored')
            return result, output
        output.append(p.stdout)
        found = re.findall(r'^test (\S+) \.\.\. (ok|FAILED)$', p.stdout, re.M)
        if sorted(n for n, _ in found) != sorted(names):
            output.append(f'Incomplete execution ({p.returncode}): not scored')
            return result, output
        result['failed'].extend(n for n, status in found if status == 'FAILED')
    result['status'] = 'detected' if result['failed'] else 'survived'
    return result, output


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('ids', nargs='*', help='mutation IDs or candidate prefixes')
    parser.add_argument('--prepare', action='store_true', help='generate patches only')
    parser.add_argument('--all', action='store_true', help='also rerun recorded results')
    args = parser.parse_args()
    data = load_manifest().DATA
    selected = [m for m in data if not args.ids or any(m['id'].startswith(s) for s in args.ids)]
    if not selected:
        parser.error('no mutations selected')
    for signum in (signal.SIGTERM, signal.SIGINT, signal.SIGHUP):
        signal.signal(signum, stop)
    with (HOME / '.lock').open('a') as lock:
        fcntl.flock(lock, fcntl.LOCK_EX)
        if git('rev-parse', 'HEAD').strip() != BASE or git('status', '--short'):
            raise SystemExit('Expected the clean pinned baseline')
        prepare(selected)
        if args.prepare:
            return
        for item in selected:
            ident = item['id']
            path = HOME / 'patches' / (ident + '.patch')
            result_path = HOME / 'logs' / (ident + '.json')
            log_path = HOME / 'logs' / (ident + '.log')
            if not args.all and result_path.exists() and json.loads(result_path.read_text())['status'] != 'error':
                continue
            applied = False
            if 'na' not in item:
                run('git', 'apply', str(path), check=True)
                applied = True
            try:
                result, output = test(item)
            finally:
                if applied:
                    run('git', 'apply', '-R', str(path), check=True)
                    if git('diff', '--exit-code'):
                        raise SystemExit('unexpected diff after reversing ' + ident)
            log_path.write_text('\n'.join(output) + '\n')
            result_path.write_text(json.dumps(result, ensure_ascii=False) + '\n')
            print(ident, result['status'], *result['failed'], flush=True)
        if git('status', '--short'):
            raise SystemExit('unexpected final changes')


if __name__ == '__main__':
    main()
