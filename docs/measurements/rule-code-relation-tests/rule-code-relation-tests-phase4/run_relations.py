#!/usr/bin/env python3
"""フェーズ0の置き換えを1つずつ git archive に当て、関係のテストだけを測る。"""
import argparse
import difflib
import json
import os
from pathlib import Path
import re
import runpy
import shlex
import subprocess
from tempfile import TemporaryDirectory

FILTER = 'movegen::tests::relations'

HERE = Path(__file__).resolve().parent
SRC = Path('crates/minase-core/src')
PHASE0 = Path('docs/measurements/rule-code-relation-tests/rule-code-relation-tests-phase0')
OLD = Path('docs/measurements/adhoc/rule-branch-mutation-check-20261201/mutants.json')
CARGO = ['nice', '-n', '10', 'cargo', 'test', '-p', 'minase-core', '--lib']
RESULT = re.compile(r'^test result: (ok|FAILED)\. (\d+) passed; (\d+) failed; (\d+) ignored;',
                    re.M)


def git(*args, cwd=None, **kwargs):
    return subprocess.run(['git', *args], cwd=cwd, check=True, **kwargs)


def patch_text(path, before, after):
    return f'diff --git a/{path} b/{path}\n' + ''.join(difflib.unified_diff(
        before.splitlines(keepends=True), after.splitlines(keepends=True),
        f'a/{path}', f'b/{path}', n=3))


def frozen_patches(tree):
    phase0 = tree / PHASE0
    definitions = runpy.run_path(str(phase0 / 'phase0_mutants.py'))['MUTATIONS']
    owners = dict(re.findall(r'^\| \[(M\d+)\]\([^)]+\) \|.*? \| `([^`]+)` \|',
                             (phase0 / 'mutations.md').read_text(), re.M))
    assert len(definitions) == 15 and len(owners) == 14
    for ident, rel, func, old, new in definitions:
        path = SRC / rel
        source = (tree / path).read_text()
        assert source.count(old) == 1, (ident, func, source.count(old))
        patch = phase0 / 'patches' / f'{ident}.patch'
        yield ident, 'phase0', path, patch, owners.get(ident), source.replace(old, new, 1)


def historical(tree, scratch):
    lines = (tree / PHASE0 / 'baseline-results.md').read_text().split('## 元の66個の変異\n')[1]
    reasons = [line for line in lines.splitlines() if line.startswith('`')]
    shared_reasons = {name: next(line for line in reasons if line.startswith(f'`{name}`'))
                      for name in ('Game', 'PredecessorGenerator', '拡張SFEN')}
    rows = {}
    for line in lines.splitlines():
        if line.startswith('| `'):
            ident, code, route, _, details = line[2:-2].split(' | ', 4)
            rows[ident.strip('`')] = code, route, details
    definitions = json.loads((tree / OLD).read_text())
    assert len(rows) == len(definitions) == 66
    for ident, code, rel, pattern, replacement, _ in definitions:
        baseline_code, route, details = rows[ident]
        assert code == baseline_code, ident
        path = SRC / rel
        if route != '到達':
            reason = details if route == '元の置き換えは適用不可' else next(
                reason for name, reason in shared_reasons.items() if name in route)
            yield ident, code, path, route, None, reason
            continue
        before = (tree / path).read_text()
        after, count = re.subn(pattern, replacement, before, flags=re.M)
        if count != 1:
            raise ValueError(f'{ident}: 現在の `{path}` に元の正規表現が{count}箇所一致する。')
        patch = scratch / f'{ident}.patch'
        patch.write_text(patch_text(path, before, after))
        yield ident, code, path, route, patch, None


def apply(tree, patch, env, reverse=False):
    git('apply', *(['-R'] if reverse else []), '--whitespace=nowarn', str(patch), cwd=tree, env=env)


def run_tests(tree, ident, env, exact=None):
    log = HERE / 'logs' / f'{ident}.log'
    command = [*CARGO, exact or FILTER, '--', '--test-threads=3']
    if exact is not None:
        command.append('--exact')
    with log.open('w') as stream:
        print(f'$ {shlex.join(command)}', file=stream, flush=True)
        result = subprocess.run(command, cwd=tree, env=env, stdout=stream, stderr=subprocess.STDOUT)
    text = log.read_text(errors='replace')
    passed = sorted(set(re.findall(r'^test (\S+) \.\.\. ok$', text, re.M)))
    failed = sorted(set(re.findall(r'^test (\S+) \.\.\. FAILED$', text, re.M)))
    match = RESULT.search(text)
    if match:
        status, n_passed, n_failed, n_ignored = match.groups()
        executed = passed + failed
        expected = (executed == [exact] if exact is not None else
                    executed and all(name.startswith(FILTER + '::') for name in executed))
        if (expected and int(n_passed) == len(passed) and int(n_failed) == len(failed)
                and int(n_ignored) == 0 and bool(result.returncode) == bool(failed) == (status == 'FAILED')):
            return {'status': '検出' if failed else '生存', 'failed': failed, 'passed': passed,
                    'exit_code': result.returncode, 'log': f'logs/{log.name}'}
    raise RuntimeError(f'{ident}: テスト結果を確認できない（cargo終了値 {result.returncode}）。{log} を参照。')


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument('--clean-only', action='store_true', help='無変異の実行と時刻・表示・grepだけを測る')
    parser.add_argument('--append', action='store_true', help='同じコミットの既存の結果を残りから続ける')
    args = parser.parse_args()
    repo = Path(git('rev-parse', '--show-toplevel', capture_output=True, text=True).stdout.strip())
    if not HERE.is_relative_to(repo):
        raise ValueError('成果物が実行するworktreeの中にない')
    head = git('rev-parse', 'HEAD', cwd=repo, capture_output=True, text=True).stdout.strip()
    env = dict(os.environ, CARGO_BUILD_JOBS='3', RUST_TEST_THREADS='3', CARGO_TERM_COLOR='never',
               TMPDIR=str(HERE),
               CARGO_TARGET_DIR=str(HERE / '.target'), GIT_CEILING_DIRECTORIES=str(HERE))
    with TemporaryDirectory(dir=HERE, prefix='.archive-') as temporary:
        tree = Path(temporary) / 'tree'
        tree.mkdir()
        archive = subprocess.Popen(['git', 'archive', head], cwd=repo, stdout=subprocess.PIPE)
        assert archive.stdout is not None
        with archive.stdout:
            subprocess.run(['tar', '-xf', '-', '-C', str(tree)], stdin=archive.stdout, check=True)
        if archive.wait() != 0:
            raise RuntimeError('git archive failed')
        fixed = list(frozen_patches(tree))
        (HERE / 'logs').mkdir(exist_ok=True)
        results = HERE / 'results.jsonl'
        existing = {}
        if args.append and results.exists():
            existing = {row['id']: row for row in map(json.loads, results.read_text().splitlines())}
            assert all(row['commit'] == head for row in existing.values())
            if existing and ('baseline' not in existing or existing['baseline']['status'] != '生存'):
                raise RuntimeError('通過を記録した無変異の基準結果がない。')
        with results.open('a' if args.append else 'x') as stream:
            def record(ident, code, **result):
                line = {'id': ident, 'code': code, 'commit': head, **result}
                print(json.dumps(line, ensure_ascii=False), file=stream, flush=True)
                print(ident, result['status'], *result.get('failed', []), flush=True)

            if 'baseline' not in existing:
                clean = run_tests(tree, 'baseline', env)
                record('baseline', 'baseline', **clean)
                if clean['status'] != '生存':
                    raise RuntimeError('変異なしのテストが失敗した。logs/baseline.log を参照。')
                subprocess.run(['python3', str(HERE / 'measure_clean.py'), str(HERE)],
                               cwd=tree, env=env, check=True)
            if args.clean_only:
                return
            tests = clean['passed'] if 'baseline' not in existing else existing['baseline']['passed']
            old = list(historical(tree, Path(temporary)))
            assert len(fixed) == 15 and len(old) == 66
            for ident, code, path, patch, owner, expected in fixed:
                if ident in existing:
                    continue
                names = [test for test in tests if test.rsplit('::', 1)[1] == owner]
                assert len(names) == (1 if owner else 0), (ident, owner, names)
                original = (tree / path).read_bytes()
                apply(tree, patch, env)
                try:
                    if (tree / path).read_text() != expected:
                        raise RuntimeError(f'{ident}: パッチと固定した置き換えが一致しない。')
                    exact = run_tests(tree, f'{ident}-exact', env, exact=names[0]) if names else None
                    result = run_tests(tree, ident, env)
                finally:
                    apply(tree, patch, env, reverse=True)
                    if (tree / path).read_bytes() != original:
                        raise RuntimeError(f'{ident}: パッチを戻した後の内容が変異の前と異なる。')
                record(ident, code, **result, owner=names[0] if names else None, exact=exact)

            for ident, code, path, route, patch, reason in old:
                if ident in existing:
                    continue
                if patch is None:
                    status = '適用不可' if route == '元の置き換えは適用不可' else '未実行'
                    record(ident, code, route=route, status=status, reason=reason)
                    continue
                original = (tree / path).read_bytes()
                apply(tree, patch, env)
                try:
                    result = run_tests(tree, ident, env)
                finally:
                    apply(tree, patch, env, reverse=True)
                    if (tree / path).read_bytes() != original:
                        raise RuntimeError(f'{ident}: パッチを戻した後の内容が変異の前と異なる。')
                record(ident, code, route=route, **result)


if __name__ == '__main__':
    main()
