#!/usr/bin/env python3
"""Run selected source mutations individually on the detached phase 0 baseline."""
import difflib
import fcntl
import os
from pathlib import Path
import re
import shlex
import signal
import subprocess
import sys

ROOT = Path(__file__).resolve().parents[4]
OUT = Path(__file__).resolve().parent
BASE = 'e473d33598004e6c7a6b712c8da182543a5bf01c'
S = 'crates/minase/src/'
C = 'crates/minase-core/src/'
A = S + 'search/alphabeta/'
T = A + 'tests/'
N = S + 'eval/nnue/network/'
P = S + 'eval/pst/'
ENV = dict(os.environ, CARGO_BUILD_JOBS='2', RUST_TEST_THREADS='2')
LIGHT = dict(
    CARGO_PROFILE_TEST_OPT_LEVEL='0',
    CARGO_PROFILE_TEST_DEBUG='0',
    CARGO_PROFILE_TEST_INCREMENTAL='true',
    CARGO_ENCODED_RUSTFLAGS='-C\x1ftarget-cpu=native',
)
STANDARD_PROFILE = {'GP07-A1', 'GP07-A2', 'GP07-B1'}
MODULES = {'A/': A, 'T/': T, 'S/': S, 'N/': N, 'P/': P, 'C/': C}
ENV.pop('MINASE_TUNING_TEST_CHILD', None)


def git(*args):
    return subprocess.check_output(['git', *args], cwd=ROOT, text=True)


def test_name(name):
    parts = name.split(':')
    if parts[0] == 'T':
        return 'search::alphabeta::tests::' + '::'.join(parts[1:])
    if parts[0] == 'N':
        return 'eval::nnue::network::tests::format::' + parts[1]
    return name


def clean():
    if git('status', '--short').strip():
        raise RuntimeError('scratch worktree is not clean')


def entries(path):
    for line in path.read_text().splitlines():
        if line and not line.startswith('#'):
            yield line.split('\t')


def expand(path):
    return MODULES[path[:2]] + path[2:]


def build_patch(changes):
    hunks = {}
    for location, old, new in changes:
        path = expand(location.split('::', 1)[0])
        old, new = (s.replace(r'\n', '\n') for s in (old, new))
        if path not in hunks:
            base = git('show', f'{BASE}:{path}')
            hunks[path] = (base, base)
        base, text = hunks[path]
        if text.count(old) != 1 or old == new:
            raise ValueError(f'{location}: expected exactly one occurrence of {old!r}, found {text.count(old)}')
        hunks[path] = (base, text.replace(old, new, 1))
    return ''.join(''.join(difflib.unified_diff(a.splitlines(True), b.splitlines(True), 'a/' + path, 'b/' + path))
                   for path, (a, b) in hunks.items())


def test_command(crate, features, scenario, *tests):
    cmd = ['nice', '-n', '10', 'cargo', 'test', '--locked', '-p', crate, '--lib']
    if features != '-':
        cmd += ['--features', features]
    cmd += ['--', '--exact', '--test-threads=2', *tests]
    shown = '$ ' + shlex.join(cmd)
    if scenario != '-':
        shown += f'  # MINASE_TUNING_TEST_CHILD={scenario}'
    return cmd, shown


def baseline_covers(path, selections):
    if not path.is_file():
        return False
    lines = path.read_text().splitlines()
    return bool(lines) and lines[-1] == 'BASELINE PASS' and all(
        test_command(*selection)[1] in lines for selection in selections
    )


def run_tests(selections, path, header, profile):
    failed = []
    invalid = []
    with path.open('w') as log:
        log.write(header + '\nCARGO_BUILD_JOBS=2 RUST_TEST_THREADS=2\n')
        for name, value in profile.items():
            log.write(f'{name}={value!r}\n')
        for crate, features, scenario, *tests in selections:
            env = ENV | profile
            if scenario != '-':
                env['MINASE_TUNING_TEST_CHILD'] = scenario
            cmd, shown = test_command(crate, features, scenario, *tests)
            log.write('\n' + shown + '\n')
            try:
                result = subprocess.run(cmd, cwd=ROOT, env=env, stdout=subprocess.PIPE,
                                        stderr=subprocess.STDOUT, text=True, timeout=360)
            except subprocess.TimeoutExpired as exc:
                log.write((exc.stdout or b'').decode(errors='replace') + '\nTIMEOUT\n')
                invalid.append('timeout')
                continue
            log.write('\n'.join(result.stdout.splitlines()[-110:]) + '\n')
            names = re.findall(r'^test (\S+) \.\.\. FAILED$', result.stdout, flags=re.M)
            ran = set(re.findall(r'^test (\S+) \.\.\. (?:ok|FAILED)$', result.stdout, flags=re.M))
            if ran != set(tests) or (result.returncode and not names):
                invalid.append(f'exit {result.returncode}, missing={sorted(set(tests) - ran)}')
            failed.extend(name if scenario == '-' else f'{name} [{scenario}]' for name in names)
    return failed, invalid


def main():
    groups = {}
    for group, crate, features, scenario, tests in entries(OUT / 'selections.tsv'):
        groups.setdefault(group, []).append((crate, features, scenario, *map(test_name, tests.split())))
    changes = {}
    definitions = {}
    for path in sorted(OUT.glob('mutants-*.tsv')):
        for row in entries(path):
            mutation, *rest = row
            if len(row) == 4:
                changes.setdefault(mutation, []).append(rest)
            else:
                group, location, description, owner, forbidden = rest
                if mutation in definitions:
                    raise ValueError(f'duplicate ID: {mutation}')
                definitions[mutation] = (group, location, description, owner, forbidden)
    prefixes = [arg for arg in sys.argv[1:] if not arg.startswith('--')]
    prepare_only = '--prepare' in sys.argv
    resume = '--resume' in sys.argv
    mutations = [m for m in definitions if not prefixes or any(m.startswith(p) for p in prefixes)]
    if not mutations or git('rev-parse', 'HEAD').strip() != BASE:
        raise RuntimeError('no mutations selected or wrong baseline')
    if not prepare_only:
        clean()
    errors = False
    for m in mutations:
        result_path = OUT / 'logs' / (m + '.result')
        if resume and result_path.exists() and result_path.read_text().startswith(('生存', '検出')):
            continue
        try:
            patch = build_patch(changes[m])
            (OUT / 'patches' / (m + '.patch')).write_text(patch)
        except (KeyError, ValueError) as exc:
            print(f'{m}\tPATCH ERROR: {exc}', flush=True)
            errors = True
            continue
        if prepare_only:
            continue
        selection = definitions[m][0]
        profile = {} if m in STANDARD_PROFILE else LIGHT
        suffix = '-opt0' if profile else ''
        baseline = OUT / 'logs' / ('base-' + selection + suffix + '.log')
        if not baseline_covers(baseline, groups[selection]):
            failed, invalid = run_tests(groups[selection], baseline, BASE, profile)
            if failed or invalid:
                print(f'{m}\tBASELINE ERROR: {failed} {invalid}', flush=True)
                errors = True
                continue
            with baseline.open('a') as log:
                log.write('BASELINE PASS\n')
        patch_path = OUT / 'patches' / (m + '.patch')
        p = str(patch_path.relative_to(ROOT))
        git('apply', p)
        try:
            failed, invalid = run_tests(groups[selection], OUT / 'logs' / (m + '.log'), BASE + ' + ' + p, profile)
        finally:
            git('apply', '-R', p)
            if git('diff', '--exit-code'):
                raise RuntimeError(f'{m}: reverse application did not restore baseline')
            clean()
        result = ('実行失敗: ' + '; '.join(invalid) if invalid else
                  '検出: ' + '; '.join(failed) if failed else '生存')
        result_path.write_text(result + '\n')
        errors |= bool(invalid)
        print(f'{m}\t{result}', flush=True)
    if not prepare_only:
        clean()
    return int(errors)


def interrupted(_signum, _frame):
    raise KeyboardInterrupt


if __name__ == '__main__':
    signal.signal(signal.SIGTERM, interrupted)
    if '--prepare' in sys.argv:
        sys.exit(main())
    with (OUT / '.run.lock').open('a') as lock:
        fcntl.flock(lock, fcntl.LOCK_EX)
        sys.exit(main())
