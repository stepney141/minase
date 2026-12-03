#!/usr/bin/env python3
"""Build a selected mutation bundle; each test process enables exactly one mutation."""
import argparse
from collections import defaultdict
import json

import run


def bundle(items):
    spans = defaultdict(list)
    with (run.HOME / 'functions.jsonl').open() as index:
        for line in index:
            node = json.loads(line)
            spans[node['file']].append(node['range']['byteOffset'])
    by_path = defaultdict(list)
    for item in items:
        by_path[item['file']].append(item)
    patches = []
    for path, cases in sorted(by_path.items()):
        before = run.git('show', f'{run.BASE}:{path}').encode()
        ranges = spans[path]
        by_function = defaultdict(list)
        for item in cases:
            changed = [old.encode() for old, _ in item['changes']]
            offsets = [(before.index(old), len(old)) for old in changed]
            start, end = min(((r['start'], r['end']) for r in ranges
                              if all(r['start'] < p and p + n < r['end'] for p, n in offsets)),
                             key=lambda span: span[1] - span[0])
            by_function[start, end].append(item)
        after = before
        previous = len(before)
        for (start, end), group in sorted(by_function.items(), reverse=True):
            if end > previous:
                raise ValueError(f'Nested function mutations in {path}')
            previous = start
            original = before[start:end].decode()
            arms = [f'        Ok("{x["id"]}") => {run.replace(original, x["changes"])},\n' for x in group]
            arms.append(f'        _ => {original},\n')
            block = f'{{\n    match std::env::var("{run.ENV}").as_deref() {{\n' + ''.join(arms) + '    }\n}'
            after = after[:start] + block.encode() + after[end:]
        patches.append(run.diff(path, before.decode(), after.decode()))
    return ''.join(patches)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('ids', nargs='*', help='mutation IDs or candidate IDs')
    parser.add_argument('--suffix', help='name this partial bundle and its controls')
    args = parser.parse_args()
    items = run.select(args.ids)
    direct = [x for x in items if x['direct']]
    selected = [x for x in items if not x['direct']]
    suffix = '-' + args.suffix if args.suffix else ''
    with run.clean_tree():
        run.prepare(items)
        run.baseline(items, f'control{suffix}')
        if selected:
            patch = run.HOME / f'selected-build{suffix}.patch'
            patch.write_text(bundle(selected))
            with run.applied(patch):
                run.baseline(selected, f'selected-control{suffix}')
                for x in selected:
                    ident = x['id']
                    result, output = run.test(x['tests'], mutation=ident, bundle=patch.name)
                    run.save(ident, dict(result, method='selected', selector=ident, bundle=patch.name), output)
        run.direct(direct)


if __name__ == '__main__':
    main()
