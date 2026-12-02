#!/usr/bin/env python3
"""Generate pinned patches and run exact baseline or single-mutation tests."""
import argparse
from collections import defaultdict
from contextlib import contextmanager
import difflib
import fcntl
import gzip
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
ENV = 'MINASE_PHASE0_TRAINER_MUTATION'


def git(*args):
    return subprocess.check_output(['git', *args], cwd=ROOT, text=True)


def select(ids):
    if any(not any(x['id'] == value or x['id'].split('-')[0] == value for x in DATA)
           for value in ids):
        raise SystemExit('Unknown mutation or candidate ID')
    return [x for x in DATA if not ids or x['id'] in ids or x['id'].split('-')[0] in ids]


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
    for name in ('logs', 'patches'):
        (HOME / name).mkdir(exist_ok=True)
    with (HOME / '.lock').open('a') as lock:
        fcntl.flock(lock, fcntl.LOCK_EX)
        if git('rev-parse', 'HEAD').strip() != BASE or git('status', '--short'):
            raise SystemExit('Expected the clean pinned baseline')
        for signum in (signal.SIGTERM, signal.SIGINT, signal.SIGHUP):
            signal.signal(signum, stop)
        try:
            yield
        finally:
            if git('status', '--short'):
                raise SystemExit('Unexpected final changes')


@contextmanager
def applied(patch):
    git('apply', '--check', str(patch))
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
    return tests


def test(tests, *, mutation=None, bundle=None):
    result = {'status': 'error', 'failed': []}
    output = []
    env = dict(os.environ, CARGO_BUILD_JOBS='2', RUST_TEST_THREADS='2')
    env.pop(ENV, None)
    if mutation:
        env[ENV] = mutation
        output.append(f'{ENV}={mutation}; one branch enabled in {bundle}')
    for target, names in sorted(tests.items(), key=lambda entry: (entry[0] != 'lib', entry[0])):
        if any(name.rsplit('::', 1)[-1].startswith('gpu_') for name in names):
            raise ValueError('GPU tests are outside the baseline')
        selector = ['--lib'] if target == 'lib' else ['--test', target]
        cmd = ['nice', '-n', '10', 'cargo', 'test', '-p', 'minase-trainer', *selector,
               '--config', 'profile.dev.package.minase-trainer.opt-level=1',
               '--config', 'profile.dev.package.minase-trainer.debug=0', '--',
               '--exact', '--test-threads=2', *sorted(names)]
        output.append('$ CARGO_BUILD_JOBS=2 RUST_TEST_THREADS=2 ' + shlex.join(cmd))
        with subprocess.Popen(cmd, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, cwd=ROOT,
                              env=env, text=True, start_new_session=True) as proc:
            try:
                stdout, _ = proc.communicate(timeout=300)
            except BaseException as error:
                os.killpg(proc.pid, signal.SIGKILL)
                stdout, _ = proc.communicate()
                if not isinstance(error, subprocess.TimeoutExpired):
                    raise
                output.extend([stdout, 'timeout: not scored'])
                return result, output
        output.append(stdout)
        found = re.findall(r'^test (\S+) \.\.\. (ok|FAILED)$', stdout, re.M)
        failed = [name for name, status in found if status == 'FAILED']
        if sorted(name for name, _ in found) != sorted(names) or bool(proc.returncode) != bool(failed):
            output.append(f'Incomplete execution ({proc.returncode}): not scored')
            return result, output
        result['failed'].extend(failed)
    result['status'] = 'detected' if result['failed'] else 'survived'
    return result, output


def compact(log):
    """Keep the assertions readable without losing the large debug dumps."""
    full = log.with_suffix('.log.gz')
    if log.stat().st_size < 1024 * 1024:
        if not log.read_bytes().startswith(b'Full output: '):
            full.unlink(missing_ok=True)
        return
    preview = log.with_suffix('.preview')
    limit = 4096
    with log.open('rb') as source, gzip.open(full, 'wb', compresslevel=1) as archive, preview.open('wb') as excerpt:
        excerpt.write(f'Full output: {full.name}\n\n'.encode())
        while part := source.readline(limit):
            archive.write(part)
            excerpt.write(part)
            if not part.endswith(b'\n') and len(part) == limit:
                omitted = 0
                while rest := source.readline(limit):
                    archive.write(rest)
                    omitted += len(rest)
                    if rest.endswith(b'\n'):
                        break
                excerpt.write(f' ... [{omitted} bytes elided]\n'.encode())
    preview.replace(log)


def save(ident, result, output):
    log = HOME / 'logs' / f'{ident}.log'
    with log.open('w') as stream:
        for part in output:
            stream.write(part)
            stream.write('\n')
    compact(log)
    (HOME / 'logs' / f'{ident}.json').write_text(json.dumps(dict(result, id=ident), ensure_ascii=False) + '\n')
    print(ident, result['status'], *result['failed'], flush=True)


def baseline(items, name):
    result, output = test(control(items))
    save(name, result, output)
    if result['status'] != 'survived':
        raise SystemExit(f'Control failed: see logs/{name}.log')


def direct(items):
    for item in items:
        ident = item['id']
        with applied(HOME / 'patches' / f'{ident}.patch'):
            result, output = test(item['tests'])
        save(ident, dict(result, method='direct'), output)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('ids', nargs='*', help='mutation IDs or candidate IDs')
    mode = parser.add_mutually_exclusive_group()
    mode.add_argument('--prepare', action='store_true')
    mode.add_argument('--control', action='store_true')
    args = parser.parse_args()
    items = select(args.ids)
    with clean_tree():
        prepare(items)
        if not args.prepare:
            baseline(items, 'control' + ('-' + '-'.join(args.ids) if args.ids else ''))
            if not args.control:
                direct(items)


if __name__ == '__main__':
    main()
