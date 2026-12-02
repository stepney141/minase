#!/usr/bin/env python3
"""Build disjoint Rust mutation branches, enabling exactly one per test process."""
import argparse
from collections import defaultdict
import json

import run

ENV = 'MINASE_PHASE0_RECORDS_MUTATION'


def bundle(items):
    spans_by_path = defaultdict(list)
    with (run.HOME / 'functions.jsonl').open() as spans:
        for line in spans:
            span = json.loads(line)
            spans_by_path[span['file']].append(span['range']['byteOffset'])
    by_path = defaultdict(list)
    for item in items:
        by_path[item['file']].append(item)
    patches = []
    for path, cases in sorted(by_path.items()):
        before = (run.ROOT / path).read_bytes()
        ranges = spans_by_path[path]
        by_function = defaultdict(list)
        for item in cases:
            offsets = []
            for old, _ in item['changes']:
                old = old.encode()
                start = before.index(old)
                offsets.append((start, start + len(old)))
            a, b = min(((r['start'], r['end']) for r in ranges
                        if all(r['start'] <= start < end <= r['end'] for start, end in offsets)),
                       key=lambda span: span[1] - span[0])
            start = before.index(b'{', a, b)
            assert before[b - 1:b] == b'}'
            assert all(start < x < y < b for x, y in offsets)
            by_function[start, b].append(item)
        after = before
        previous_start = len(before)
        for (start, end), cases_at_function in sorted(by_function.items(), reverse=True):
            assert end <= previous_start
            previous_start = start
            original = before[start:end].decode()
            arms = [f'        Ok("{item["id"]}") => {run.replace(original, item["changes"])},\n'
                    for item in cases_at_function]
            arms.append(f'        _ => {original},\n')
            block = '{\n    match std::env::var("' + ENV + '").as_deref() {\n' + ''.join(arms) + '    }\n}'
            after = after[:start] + block.encode() + after[end:]
        patches.append(run.diff(path, before.decode(), after.decode()))
    return ''.join(patches)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('ids', nargs='*', help='mutation IDs or candidate prefixes')
    parser.add_argument('--supplement', action='store_true', help='record a separate supplemental bundle')
    args = parser.parse_args()
    items = [item for item in run.select(args.ids) if 'python' not in item['tests']]
    if not items:
        raise SystemExit('No Rust mutations selected; run Python mutations with run.py')
    with run.clean_tree():
        run.prepare(items)
        suffix = '-supplement' if args.supplement else ''
        patch = run.HOME / f'selected-build{suffix}.patch'
        patch.write_text(bundle(items))
        run.git('apply', '--check', str(patch))
        with run.applied(patch):
            run.baseline(items, f'selected-control{suffix}')
            for item in items:
                ident = item['id']
                result, output = run.test(item['tests'], mutation=ident, bundle_name=patch.name)
                run.save(ident, dict(result, method='selected', selector=ident, bundle=patch.name), output)


if __name__ == '__main__':
    main()
