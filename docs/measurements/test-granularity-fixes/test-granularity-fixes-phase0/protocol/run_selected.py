#!/usr/bin/env python3
"""Build a test executable with disjoint mutation paths; enable exactly one per process.

The tracked tests are never edited. Run run.py ID to reproduce with an unguarded
standalone patch. Both runners use the same test filters and Cargo profile.
"""
from collections import defaultdict
import fcntl
import json
import os
from functools import lru_cache
import signal
import sys

import run as harness

ENV = 'MINASE_PHASE0_PROTOCOL_MUTATION'
FUNCTIONS = harness.HOME / 'functions.jsonl'

@lru_cache(None)
def functions(path):
    with FUNCTIONS.open() as collected:
        return [entry['range']['byteOffset'] for line in collected
                if (entry := json.loads(line))['file'] == path]


def locate(source, path, changes):
    offsets = []
    for old, _ in changes:
        old = old.encode()
        assert source.count(old) == 1, (path, old)
        start = source.index(old)
        offsets.append((start, start + len(old)))
    matches = [f for f in functions(path)
               if all(f['start'] <= start <= end <= f['end'] for start, end in offsets)]
    if not matches:
        raise ValueError(f'No containing function: {path}: {changes!r}')
    item = min(matches, key=lambda f: f['end'] - f['start'])
    start, end = source.index(b'{', item['start'], item['end']), item['end']
    assert source[end-1:end] == b'}'
    assert all(start <= a <= b <= end for a, b in offsets)
    return start, end


def bundle(data):
    import difflib
    grouped = defaultdict(list)
    for item in data:
        if 'na' not in item:
            grouped[harness.source_path(item['file'])].append(item)
    patch = []
    for path, items in sorted(grouped.items()):
        before = harness.Path(path).read_bytes()
        by_function = defaultdict(list)
        for item in items:
            by_function[locate(before, path, item['changes'])].append(item)
        after = before
        previous_start = len(before)
        for (start, end), members in sorted(by_function.items(), reverse=True):
            assert end <= previous_start
            previous_start = start
            original = before[start:end].decode()
            indent = ' ' * (start - before.rfind(b'\n', 0, start) - 1)
            # Indent only the inserted lines. Preserve string literals in the original body.
            prefix = '\n        '
            pieces = ['{', prefix, f'match std::env::var("{ENV}").as_deref() {{']
            for item in members:
                mutated = original
                for old, new in item['changes']:
                    assert mutated.count(old) == 1, (item['id'], old)
                    mutated = mutated.replace(old, new, 1)
                selector = item.get('selector', item['id'])
                pieces.extend([prefix, f'    Ok("{selector}") => ', mutated, ','])
            pieces.extend([prefix, '    _ => ', original, ',', prefix, '}', '\n', ' ' * len(indent), '}'])
            after = after[:start] + ''.join(pieces).encode() + after[end:]
        patch.append(f'diff --git a/{path} b/{path}\n')
        patch.extend(difflib.unified_diff(before.decode().splitlines(True), after.decode().splitlines(True),
                                         fromfile='a/' + path, tofile='b/' + path))
    return ''.join(patch)


def save(result, output, name=None):
    root = harness.HOME / 'logs'
    ident = name or result['id']
    (root / (ident + '.log')).write_text('\n'.join(output) + '\n')
    (root / (ident + '.json')).write_text(json.dumps(result, ensure_ascii=False) + '\n')


def main():
    data = harness.load_manifest().DATA
    selectors = sys.argv[1:]
    if selectors:
        data = [m for m in data if any(m['id'].startswith(s) for s in selectors)]
    if not data:
        raise SystemExit('No mutations selected')
    os.environ.pop(ENV, None)
    for signum in (signal.SIGTERM, signal.SIGINT, signal.SIGHUP):
        signal.signal(signum, harness.stop)
    home = harness.HOME
    with (home / '.lock').open('a') as lock:
        fcntl.flock(lock, fcntl.LOCK_EX)
        if harness.git('rev-parse', 'HEAD').strip() != harness.BASE or harness.git('status', '--short'):
            raise SystemExit('Expected the clean pinned baseline')
        harness.prepare(data)
        for item in data:
            if 'na' not in item:
                path = home / 'patches' / (item['id'] + '.patch')
                harness.run('git', 'apply', '--check', str(path), check=True)
        members = [item for item in data if 'na' not in item]
        patch = home / 'selected-build.patch'
        patch.write_text(bundle(members))
        harness.run('git', 'apply', str(patch), check=True)
        try:
            control = defaultdict(set)
            for item in members:
                for target, names in item['tests'].items():
                    control[target].update(names)
            control = {target: sorted(names) for target, names in control.items()}
            result, output = harness.test({'id': 'CONTROL', 'tests': control})
            save(result, output, 'selected-control')
            print('CONTROL', result['status'], *result['failed'], flush=True)
            if result['status'] != 'survived':
                raise SystemExit('Unmutated control failed: see logs/selected-control.log')
            for item in data:
                ident = item['id']
                path = home / 'logs' / (ident + '.json')
                if path.exists() and json.loads(path.read_text())['status'] in {'detected', 'survived', 'na'}:
                    continue
                selector = item.get('selector', ident)
                os.environ[ENV] = selector
                result, output = harness.test(item)
                if 'na' not in item:
                    output.insert(0, f'{ENV}={selector}; one branch enabled in selected-build.patch')
                    result['selector'] = selector
                    result['method'] = 'selected'
                save(result, output)
                print(ident, result['status'], *result['failed'], flush=True)
        finally:
            harness.run('git', 'apply', '-R', str(patch), check=True)
            print(harness.git('diff', '--exit-code'), end='')
            if harness.git('status', '--short'):
                raise SystemExit('Unexpected final changes')


if __name__ == '__main__':
    main()
