#!/usr/bin/env python3
"""固定済みの変異を1つずつ独立した git archive に当て、既存のテストの結果を保存する。"""
import argparse
import difflib
import json
import os
from pathlib import Path
import re
import subprocess
from tempfile import TemporaryDirectory

from phase0_mutants import MUTATIONS

HERE = Path(__file__).resolve().parent
SRC = Path('crates/minase-core/src')
OLD = Path('docs/measurements/adhoc/rule-branch-mutation-check-20261201/mutants.json')
CARGO = ['nice', '-n', '10', 'cargo', 'test', '-p', 'minase-core', '--lib', '--tests',
         '--no-fail-fast', '--', '--test-threads=2']
L2_OBSOLETE = {
    'L2-off': '先獅子の記録を捕獲升だけにした後、代入の書式と述語が変わり、元の正規表現が一致しない。',
    'L2-any-square': '先獅子の記録の型は捕獲升だけになり、比較対象に trigger.square がない。',
    'L2-unpromoted': '成否の判定は専用の述語内へ移り、元のファイルに is_some_and(PieceCode::is_promoted) がない。D2では記録升に獅子が残るなら直前に成った麒麟なので、同じ意味の変異は合法手を変えない。',
    'kirin-flag': '麒麟が成ったことを別に記録する状態がなくなり、その代入をする式がない。',
}


def git(*args, cwd=None, **kwargs):
    return subprocess.run(['git', *args], cwd=cwd, check=True, **kwargs)


def patch_text(path, before, after):
    return f'diff --git a/{path} b/{path}\n' + ''.join(difflib.unified_diff(
        before.splitlines(keepends=True), after.splitlines(keepends=True),
        f'a/{path}', f'b/{path}', n=3))


def frozen_patches(tree, prepare):
    for ident, rel, func, old, new in MUTATIONS:
        path = SRC / rel
        source = (tree / path).read_text()
        assert source.count(old) == 1, (ident, func, source.count(old))
        content = patch_text(path, source, source.replace(old, new, 1))
        patch = HERE / 'patches' / f'{ident}.patch'
        if prepare:
            patch.write_text(content)
        elif patch.read_text() != content:
            raise ValueError(f'{ident}: the patch disagrees with the frozen replacement')
        yield ident, 'phase0', path, patch, None


def historical(tree, scratch):
    for ident, code, rel, pattern, replacement, _ in json.loads((tree / OLD).read_text()):
        path = SRC / rel
        if not (tree / path).is_file():
            yield ident, code, path, None, f'置き換え先のファイルがない：{path}'
            continue
        before = (tree / path).read_text()
        after, count = re.subn(pattern, replacement, before, flags=re.M)
        if count != 1:
            reason = L2_OBSOLETE.get(ident, f'現在の `{path}` に元の正規表現が{count}箇所一致する。1箇所ではないので置き換えない。')
            yield ident, code, path, None, reason
            continue
        patch = scratch / f'{ident}.patch'
        patch.write_text(patch_text(path, before, after))
        yield ident, code, path, patch, None


def apply(tree, patch, env, reverse=False):
    git('apply', *(['-R'] if reverse else []), '--whitespace=nowarn', str(patch), cwd=tree, env=env)


def run_tests(tree, ident, env):
    log = HERE / 'logs' / f'{ident}.log'
    with log.open('wb') as stream:
        result = subprocess.run(CARGO, cwd=tree, env=env, stdout=stream, stderr=subprocess.STDOUT)
    text = log.read_text(errors='replace')
    failed = sorted(set(re.findall(r'^test (\S+) \.\.\. FAILED$', text, re.M)))
    if not result.returncode:
        return {'status': '生存', 'failed': []}
    if failed and not re.search(r'^error: could not compile', text, re.M):
        return {'status': '検出', 'failed': failed}
    return {'status': '適用不可', 'reason': f'テスト結果を得られなかった（cargoの終了値 {result.returncode}）。logs/{ident}.log を参照。'}


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument('--prepare-only', action='store_true', help='変異のパッチだけを生成する')
    parser.add_argument('--append', action='store_true', help='同じコミットの既存の結果を残りから続ける')
    args = parser.parse_args()
    repo = Path(git('rev-parse', '--show-toplevel', capture_output=True, text=True).stdout.strip())
    if not HERE.is_relative_to(repo):
        raise ValueError('成果物が実行するworktreeの中にない')
    head = git('rev-parse', 'HEAD', cwd=repo, capture_output=True, text=True).stdout.strip()
    env = dict(os.environ, CARGO_BUILD_JOBS='2', RUST_TEST_THREADS='2', CARGO_TERM_COLOR='never',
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
        fixed = list(frozen_patches(tree, args.prepare_only))
        if args.prepare_only:
            return
        (HERE / 'logs').mkdir(exist_ok=True)
        results = HERE / 'baseline-results.jsonl'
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
            old = list(historical(tree, Path(temporary)))
            assert len(fixed) == 15 and len(old) == 66
            for ident, code, path, patch, reason in fixed + old:
                if ident in existing:
                    continue
                if patch is None:
                    record(ident, code, status='適用不可', reason=reason)
                    continue
                original = (tree / path).read_bytes()
                apply(tree, patch, env)
                try:
                    result = run_tests(tree, ident, env)
                finally:
                    apply(tree, patch, env, reverse=True)
                    if (tree / path).read_bytes() != original:
                        raise RuntimeError(f'{ident}: パッチを戻した後の内容が変異の前と異なる。')
                record(ident, code, **result)


if __name__ == '__main__':
    main()
