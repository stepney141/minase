#!/usr/bin/env python3
"""無変異の同じテストバイナリで所要時間を測り、表示と呼び出しを調べる。"""
import json
import os
from pathlib import Path
import re
import shlex
import statistics
import subprocess
import sys
import time

HERE = Path(sys.argv[1])
LOGS = HERE / 'logs'
FILTER = 'movegen::tests::relations'
EMPTY = '__relation_phase4_no_such_test__'
RELATIONS = Path('crates/minase-core/src/movegen/tests/relations')
CARGO = ['nice', '-n', '10', 'cargo', 'test', '-p', 'minase-core', '--lib']
REPORT = re.compile(r'^test result: ok\. (\d+) passed; 0 failed; 0 ignored;', re.M)


def checked(command, cwd=None, env=None):
    return subprocess.check_output(command, cwd=cwd, env=env, stderr=subprocess.STDOUT, text=True)


def timed(command, expected):
    start = time.perf_counter()
    text = checked(command, cwd='crates/minase-core', env=dict(os.environ, RUST_TEST_THREADS='1'))
    elapsed = time.perf_counter() - start
    match = REPORT.search(text)
    if match is None or int(match[1]) != expected:
        raise RuntimeError(text)
    return elapsed


def timings():
    baseline = (LOGS / 'baseline.log').read_text()
    count = int(REPORT.search(baseline)[1])
    executable = re.search(r'^\s*Running unittests src/lib.rs \(([^)]+)\)$', baseline, re.M)[1]
    command = ['nice', '-n', '10', str(Path(executable).resolve())]
    before = checked(['uptime']).strip()
    samples = []
    for _ in range(5):
        control = timed([*command, EMPTY], 0)
        selected = timed([*command, FILTER], count)
        samples.append({'selected': selected, 'control': control, 'difference': selected - control})
    after = checked(['uptime']).strip()
    differences = [sample['difference'] for sample in samples]
    return {'executable': executable, 'filter': FILTER, 'control_filter': EMPTY, 'test_count': count,
            'uptime_before': before, 'uptime_after': after, 'samples': samples,
            'median': statistics.median(differences), 'max': max(differences)}


def displays(test_count):
    command = [*CARGO, FILTER, '--', '--show-output', '--test-threads=3']
    runs = []
    for run in (1, 2):
        text = checked(command)
        (LOGS / f'show-output-{run}.log').write_text(f'$ {shlex.join(command)}\n' + text)
        if int(REPORT.search(text)[1]) != test_count:
            raise RuntimeError('表示確認で実行件数が変わった。')
        lines = sorted(re.findall(r'^(?:F[1-3]|L-[A-H]|P-[A-E]|T-[A-C]|Promotion table)[^\n]*=\d+[^\n]*$', text, re.M))
        (HERE / f'counts-{run}.txt').write_text(''.join(line + '\n' for line in lines))
        runs.append(lines)
    required = {*(f'F{i}' for i in range(1, 4)), *(f'L-{c}' for c in 'ABCDEFGH'),
                *(f'P-{c}' for c in 'ABCDE'), *(f'T-{c}' for c in 'ABC')}
    observed = {re.split(r'[ :]', line)[0] for line in runs[0]}
    if not required <= observed or runs[0] != runs[1]:
        raise RuntimeError(f'表示の差または欠落（{required - observed}）。counts-*.txt を参照。')
    return {'line_count': len(runs[0]), 'identical': True}


def grep_checks():
    checks = [
        ['grep', '-RnE', '--include=*.rs', 'special_move_is_legal|lion_capturer_promoted_to_lion|attackers_to_by', str(RELATIONS)],
        ['grep', '-RnE', '--include=*.rs', 'promotion_choice_for', 'crates'],
    ]
    results = []
    with (HERE / 'grep.log').open('w') as log:
        for command in checks:
            result = subprocess.run(command, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True)
            print(f'$ {shlex.join(command)}\n{result.stdout}[終了値 {result.returncode}]', file=log)
            if result.returncode not in (0, 1):
                raise RuntimeError(result.stdout)
            results.append(result.stdout.splitlines())
    # テスト用モジュールと補助だけを選び、許可された promotion.rs を除く。
    unexpected = [line for line in results[1]
                  if re.search(r'/(?:tests(?:/|\.rs:)|test_support(?:/|\.rs:)|test_util(?:/|\.rs:))',
                               line.split(':', 1)[0] + ':')
                  and not line.startswith(f'{RELATIONS}/promotion.rs:')]
    return {'forbidden_matches': results[0], 'promotion_matches': results[1],
            'promotion_outside_allowed': unexpected}


def main():
    timing = timings()
    grep = grep_checks()
    with (HERE / 'clean-measurements.json').open('w') as stream:
        json.dump({'timing': timing, 'grep': grep, 'displays': displays(timing['test_count'])},
                  stream, ensure_ascii=False, indent=2)
        stream.write('\n')


if __name__ == '__main__':
    main()
