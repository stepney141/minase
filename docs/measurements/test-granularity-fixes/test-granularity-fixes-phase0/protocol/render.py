#!/usr/bin/env python3
"""Build the Markdown handoff from the cases and actual per-variant results."""
from collections import Counter, defaultdict
import json
from pathlib import Path
import sys

from cases import DATA
from run import BASE, HOME, source_path

MODULES = {
    'diagnostics::bench::tests': 'diagnostics/bench.rs',
    'diagnostics::nn_fixture::tests': 'diagnostics/nn_fixture.rs',
    'harness::engine::network_tests': 'harness/engine/network_tests.rs',
    'harness::engine::tests': 'harness/engine/tests.rs',
    'harness::engine::probe::tests': 'harness/engine/probe.rs',
    'match_runner::resume::tests': 'bin/minase/match_runner/resume.rs',
    'protocol::cecp::tests': 'protocol/cecp.rs',
    'protocol::usi::diagnostics::tests': 'protocol/usi/diagnostics.rs',
    'protocol::usi::local::tests': 'protocol/usi/local/tests.rs',
    'protocol::usi::tests': 'protocol/usi.rs',
    'search::mcts::engine::tests': 'search/mcts/engine/tests.rs',
    'search::searcher::tests': 'search/searcher.rs',
    'usi_random::tests': 'bin/minase/usi_random.rs',
}
for module in ('diagnostics', 'history', 'mcts_options', 'multipv', 'nn_diagnostics'):
    MODULES['protocol::usi::tests::' + module] = 'protocol/usi/tests/' + module + '.rs'
for module in ('capture_history', 'network'):
    MODULES['search::alphabeta::tests::' + module] = 'search/alphabeta/tests/' + module + '.rs'


def test_locations(item):
    for target, names in item['tests'].items():
        for name in names:
            if target in {'lib', 'bin'}:
                mod, _, function = name.rpartition('::')
                yield source_path(MODULES[mod]), function
            else:
                yield source_path(f'tests/{target}.rs'), name


def cycle(item):
    filename = HOME / 'logs' / (item['id'] + '.json')
    if filename.is_file():
        return json.loads(filename.read_text())
    return {'status': 'pending', 'failed': []}


def row(item, result):
    ident = item['id']
    patch_path = 'patches/' + ident + '.patch'
    log_path = 'logs/' + ident + '.log'
    status = result['status']
    if status == 'detected':
        outcome = '検出（' + '、'.join('`'+name+'`' for name in result['failed']) + '）'
    elif status == 'survived':
        outcome = '生存'
    elif status == 'na':
        outcome = '適用不可（' + result['reason'] + '）'
    else:
        outcome = '未判定（' + status + '）'
    test_file, test_name = item['future']
    patch_link = f'[{Path(patch_path).name}]({patch_path})'
    if status == 'na':
        patch_link += '（理由のみ）'
    return ' | '.join([
        '', ident, f'`{source_path(item["file"])}::{item["function"]}`', item['description'], patch_link,
        f'`{source_path(test_file)}::{test_name}`', item['excluded'], f'{outcome} ([ログ]({log_path}))', '',
    ])


def main():
    by_candidate = defaultdict(list)
    counts = defaultdict(Counter)
    exceptions = []
    for item in DATA:
        ident = item['id']
        candidate, group = ident.split('-')
        result = cycle(item)
        by_candidate[candidate].append((item, result))
        counts[candidate].update([group[0], result['status']])
        if (group[0] == 'A' and result['status'] != 'detected') or result['status'] in ('error', 'pending'):
            exceptions.append(ident)
    lines = [
        '# フェーズ0の変異一覧：プロトコルのセッションと診断', '',
        f'基点は `{BASE}`。範囲はGP01、GP02、GH01〜GH14、GS05、GS13、GS14、GS15、GS19、GS24の22候補。',
        'パッチは基点用であり、フェーズ1のコードへは置き換えの意味を保って当て直す。',
        '適用不可の `.patch` には無変更の理由を記録した。差分としては適用しない。',
        '実行方法、判定方法、測定外の事項は [README.md](README.md) を参照。', '',
        '## 候補別の集計', '',
        '| 候補 | 組A | 組B | 検出 | 生存 | 適用不可 | 未判定 |',
        '|---|---:|---:|---:|---:|---:|---:|',
    ]
    keys = ['A', 'B', 'detected', 'survived', 'na']
    total = Counter()
    for candidate in by_candidate:
        count = counts[candidate]
        total.update(count)
        values = [count[key] for key in keys] + [count['pending'] + count['error']]
        lines.append('| ' + ' | '.join([candidate] + [str(value) for value in values]) + ' |')
    values = [total[key] for key in keys] + [total['pending'] + total['error']]
    lines.append('| 合計 | ' + ' | '.join(str(value) for value in values) + ' |')
    if exceptions:
        lines.extend(['', '未判定または組Aの検出未確認: ' + '、'.join(exceptions)])
    for candidate, results in by_candidate.items():
        lines.extend(['', f'## {candidate}', '', '対象のテストと同じ判断を確かめた追加テスト：'])
        locations = defaultdict(set)
        for item, _ in results:
            for filename, function in test_locations(item):
                locations[filename].add(function)
        for filename, names in locations.items():
            lines.append('- `' + filename + '`：' + '、'.join('`' + name + '`' for name in sorted(names)))
        lines.extend(['', '判断のある段と、配線を確認した段：'])
        locations = defaultdict(set)
        for item, _ in results:
            locations[source_path(item['file'])].add(item['function'])
        for filename, names in locations.items():
            lines.append('- `' + filename + '`：' + '、'.join('`' + name + '`' for name in sorted(names)))
        lines.extend(['', '| ID | 箇所 | 置き換え | パッチ | 変更後の担当テスト（予定） | 準備しない資源 | 基点の結果 |',
                      '|---|---|---|---|---|---|---|'])
        lines.extend(row(item, result) for item, result in sorted(results, key=lambda pair: pair[0]['id']))
    (HOME / 'mutations.md').write_text('\n'.join(lines) + '\n')
    if exceptions and '--draft' not in sys.argv:
        raise SystemExit('Unresolved rows: ' + ' '.join(exceptions))


if __name__ == '__main__':
    main()
