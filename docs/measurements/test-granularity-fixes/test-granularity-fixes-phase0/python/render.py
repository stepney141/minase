#!/usr/bin/env python3
"""Render case metadata, observed test names, and manually reviewed verdicts."""
from collections import Counter
import json
from pathlib import Path

from cases import CASES, CONTROLS

HERE = Path(__file__).resolve().parent
RESULTS = HERE / 'logs'


def log_result(path):
    lines = path.read_text().splitlines() if path.exists() else []
    if lines and lines[-1].startswith('{'):
        return json.loads(lines[-1])
    return {}


def reviewed(case, verdicts, control_passes):
    path = RESULTS / f'{case.id}.log'
    if case.id not in verdicts or not path.exists():
        return '未判定', '未判定'
    status, reason = verdicts[case.id]
    log = log_result(path)
    if list(log) != list(case.tests):
        raise ValueError(f'{case.id}: test list differs from log')
    if status == '検出':
        failed = [item.rsplit('.', 1)[-1] for item, value in log.items() if value == 'fail']
        if not failed:
            raise ValueError(f'{case.id}: no named failure')
        unconfirmed = [item for item, value in log.items() if value == 'fail' and item not in control_passes]
        if unconfirmed:
            raise ValueError(f'{case.id}: missing unmutated passes: {unconfirmed}')
        label = f'{status}（' + '、'.join(f'`{test}`' for test in failed) + '）'
    elif status == '生存':
        if set(log.values()) != {'pass'}:
            raise ValueError(f'{case.id}: not all tests passed')
        label = status
    elif status == '適用不可':
        label = status
    else:
        raise ValueError(status)
    return status, f'{label}。{reason} ([ログ](logs/{case.id}.log))'


def main():
    verdicts = {}
    for line in (HERE / 'verdicts.tsv').read_text().splitlines():
        if line and not line.startswith('#'):
            ident, status, reason = line.split('\t', 2)
            verdicts[ident] = (status, reason)
    output = [
        '# zeroと同梱のPythonのテストの基点変異', '',
        '基点は `e473d33598004e6c7a6b712c8da182543a5bf01c`。対象はGC16〜GC23の8候補である。',
        'パッチは基点用であり、フェーズ5では置き換えの意味を保って改修後のソースへ当て直す。',
        '組Aは基点で検出した判断の変異、組Bは基点の成否を問わず改修後に検出する変異である。',
        '再現手順、点検との対応、および検出を保つ条件は [README.md](README.md) を参照。', '',
        '## 候補別の集計', '',
        '| 候補 | 組A | 組B | 検出 | 生存 | 適用不可 | 未判定 |',
        '|---|---:|---:|---:|---:|---:|---:|',
    ]
    controls = {candidate: log_result(RESULTS / f'control-{candidate}.log') for candidate in CONTROLS}
    control_passes = {test for result in controls.values() for test, status in result.items() if status == 'pass'}
    rows = []
    total = Counter()
    columns = ('A', 'B', '検出', '生存', '適用不可', '未判定')
    for candidate, primary in CONTROLS.items():
        cases = sorted((case for case in CASES if case.id.startswith(candidate)), key=lambda case: case.id)
        count = Counter()
        rows += ['', f'## {candidate}']
        control = controls[candidate]
        if control:
            passed = sum(value == 'pass' for value in control.values())
            rows += ['', f'未変異：{len(control)}件中{passed}件通過 ([ログ](logs/control-{candidate}.log))。']
        rows += ['', '対象のテストと同じ判断を確かめた追加テスト：']
        for test in dict.fromkeys([*primary, *(test for case in cases for test in case.tests)]):
            rows.append(f'- `{test}`')
        rows += ['', '判断のある段と、配線を確認した段：']
        for path, symbol in dict.fromkeys((case.path, case.symbol) for case in cases):
            rows.append(f'- `{path}`：`{symbol}`')
        rows += ['', '| ID | 箇所 | 置き換え | パッチ | 変更後の担当テスト（予定） | 準備しない資源 | 基点の結果 |',
                 '|---|---|---|---|---|---|---|']
        for case in cases:
            group = case.id.split('-')[1][0]
            status, label = reviewed(case, verdicts, control_passes)
            if group == 'A' and status not in ('検出', '未判定'):
                raise ValueError(f'{case.id}: Group A requires a detected mutation')
            count.update((group, status))
            rows.append(f'| {case.id} | `{case.path}::{case.symbol}` | {case.description} | '
                        f'[{case.id}.patch](patches/{case.id}.patch) | `{case.owner}` | {case.resources} | {label} |')
        total.update(count)
        output.append(f'| {candidate} | ' + ' | '.join(str(count[name]) for name in columns) + ' |')
    output.append('| 合計 | ' + ' | '.join(str(total[name]) for name in columns) + ' |')
    (HERE / 'mutations.md').write_text('\n'.join(output + rows) + '\n')


if __name__ == '__main__':
    main()
