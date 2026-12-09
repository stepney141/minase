#!/usr/bin/env python3
"""Render the pinned trainer cases and exact baseline outcomes."""
import argparse
from collections import Counter, defaultdict
import json

from cases import DATA, I, LAYER, S, SIMPLE
from run import BASE, HOME

MODULES = {
    'nnue::simple::tests': SIMPLE + 'tests.rs',
    'nnue::layerstack::tests': LAYER + 'tests.rs',
    'data::spill::tests': S + 'data/spill.rs',
    'diagnostics::nnue_moves::tests': S + 'diagnostics/nnue_moves.rs',
    'nn::checkpoint::tests': S + 'nn/checkpoint.rs',
}


def test_locations(item):
    for target, names in item['tests'].items():
        for name in names:
            if target == 'lib':
                module, _, name = name.rpartition('::')
                yield MODULES[module], name
            else:
                yield I + target + '.rs', name


def result(item):
    file = HOME / 'logs' / (item['id'] + '.json')
    if file.is_file():
        outcome = json.loads(file.read_text())
        if outcome['id'] != item['id']:
            raise ValueError(f'ID does not match {file}')
        return outcome
    return {'status': 'pending', 'failed': []}


def row(item, outcome):
    ident = item['id']
    status = outcome['status']
    if status == 'detected':
        rendered = '検出（' + '、'.join(f'`{name}`' for name in outcome['failed']) + '）'
    elif status == 'survived':
        rendered = '生存'
    elif status == 'na':
        rendered = '適用不可（' + outcome['reason'] + '）'
    else:
        rendered = '未判定（' + status + '）'
    test_file, test_name = item['future']
    return ' | '.join([
        '', ident, f'`{item["file"]}::{item["function"]}`', item['description'],
        f'[{ident}.patch](patches/{ident}.patch)', f'`{test_file}::{test_name}`',
        item['excluded'], f'{rendered} ([ログ](logs/{ident}.log))', '',
    ])


def locations_listing(locations):
    groups = defaultdict(set)
    for filename, name in locations:
        groups[filename].add(name)
    return [f'- `{filename}`：' + '、'.join(f'`{name}`' for name in sorted(names))
            for filename, names in sorted(groups.items())]


def count_row(name, count):
    values = [count[key] for key in ('A', 'B', 'detected', 'survived', 'na')]
    values.append(count['pending'] + count['error'])
    return '| ' + ' | '.join([name, *map(str, values)]) + ' |'


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--draft', action='store_true', help='render before all cases are scored')
    args = parser.parse_args()
    groups = defaultdict(list)
    counts = defaultdict(Counter)
    unresolved = []
    for item in DATA:
        ident = item['id']
        candidate, group = ident.split('-')
        outcome = result(item)
        status = outcome['status']
        groups[candidate].append((item, outcome))
        counts[candidate].update((group[0], status))
        if status in {'error', 'pending'} or (group[0] == 'A' and status != 'detected'):
            unresolved.append(ident)
    lines = [
        '# Rustの学習器の基点変異', '',
        f'基点は `{BASE}`。対象はGC01〜GC09、GC11〜GC13、GC28、GC29の14候補である。',
        'パッチは基点用であり、フェーズ4のコードへは置き換えの意味を保って当て直す。',
        '組Aは基点で検出した判断の変異、組Bは基点の成否を問わず改修後に検出する変異である。',
        '再現手順、点検との対応、および検出を保つ条件は [README.md](README.md) を参照。', '',
        '## 候補別の集計', '',
        '| 候補 | 組A | 組B | 検出 | 生存 | 適用不可 | 未判定 |',
        '|---|---:|---:|---:|---:|---:|---:|',
    ]
    lines.extend(count_row(candidate, count) for candidate, count in counts.items())
    lines.append(count_row('合計', sum(counts.values(), Counter())))
    for candidate, results in groups.items():
        if not all(counts[candidate][group] for group in ('A', 'B')):
            unresolved.append(f'{candidate} (組不足)')
        lines.extend(['', f'## {candidate}', '', '対象のテストと同じ判断を確かめた追加テスト：'])
        lines.extend(locations_listing(entry for item, _ in results for entry in test_locations(item)))
        lines.extend(['', '判断のある段と、配線を確認した段：'])
        lines.extend(locations_listing((item['file'], item['function']) for item, _ in results))
        lines.extend(['', '| ID | 箇所 | 置き換え | パッチ | 変更後の担当テスト（予定） | 準備しない資源 | 基点の結果 |',
                      '|---|---|---|---|---|---|---|'])
        lines.extend(row(item, outcome) for item, outcome in sorted(results, key=lambda pair: pair[0]['id']))
    if unresolved and not args.draft:
        raise SystemExit('Unresolved: ' + ', '.join(unresolved))
    (HOME / 'mutations.md').write_text('\n'.join(lines) + '\n')


if __name__ == '__main__':
    main()
