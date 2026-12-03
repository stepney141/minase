#!/usr/bin/env python3
"""Render the test selections, mutation catalogue, and observed results as Markdown."""
from collections import Counter
import re
import sys

from run import A, C, N, OUT, P, S, T, BASE, entries, test_name

ORDER = ('GP07 GS01 GS02 GS03 GS04 GS06 GS07 GS09 GS10 GS11 GS12 GS16 GS17 GS18 '
         'GS20 GS21 GS22 GS23 GS25 GC10 GC14 GC15').split()
TUNING_TARGETS = {
    'ponder bonus integration': [
        'T/time.rs::ponder_bonus_requires_a_marked_normal_zero_byoyomi_clock',
        'T/time.rs::ponder_bonus_excludes_hit_ponder_movetime_and_byoyomi_period',
    ],
    'time instability integration': [
        'T/time.rs::initial_previous_time_reduction_controls_the_first_scaled_budget',
    ],
    'disabled history decay': [
        'T/history.rs::zero_decay_clears_history_between_searches',
    ],
    'disabled capture history decay': [
        'T/capture_history.rs::zero_decay_clears_capture_history_between_searches',
    ],
}


def test_file(name):
    if name.startswith('T:'):
        _, module, fn = name.split(':')
        return f'T/{module}.rs::{fn}'
    if name.startswith('N:'):
        return 'N/tests/format.rs::' + name[2:]
    if name.startswith('eval::pst::fm::tests::'):
        return 'P/fm.rs::' + name.rsplit('::', 1)[1]
    if name.startswith('eval::pst::tests::fm_tests::'):
        return 'P/tests.rs::' + name.rsplit('::', 1)[1]
    if name.startswith('movegen::') or name.startswith(('predecessor::', 'piece::')):
        root = 'C/'
    else:
        root = 'S/'
    module, fn = name.rsplit('::', 1)
    return root + module.replace('::', '/') + '.rs::' + fn


def observed(mid):
    result = OUT / 'logs' / (mid + '.result')
    if not result.exists():
        return '未実行', ''
    marker, _, body = result.read_text().strip().partition(': ')
    if marker == '検出':
        failures = []
        scenario = ''
        for line in (OUT / 'logs' / (mid + '.log')).read_text().splitlines():
            if line.startswith('$ '):
                scenario = line.partition('# MINASE_TUNING_TEST_CHILD=')[2]
            match = re.fullmatch(r'test (\S+) \.\.\. FAILED', line)
            if match:
                failures.append(f'`{match[1]}`' + (f'（`{scenario}`）' if scenario else ''))
        if failures:
            body = '、'.join(failures)
    return marker, body


def main():
    selections = {group: [] for group in ORDER}
    for group, _, features, scenario, tests in entries(OUT / 'selections.tsv'):
        selections[group].extend((test_file(name), test_name(name), features, scenario) for name in tests.split())
    definitions = {group: [] for group in ORDER}
    for path in sorted(OUT.glob('mutants-*.tsv')):
        for row in entries(path):
            if len(row) == 6:
                mid, group, *fields = row
                definitions[group].append((mid, *fields))
    observations = {mid: observed(mid) for rows in definitions.values() for mid, *_ in rows}
    output = [f'# 探索、評価、局面の演算の変異（フェーズ0）', '', f'基点：`{BASE}`。', '',
              '組Aは、基点のテストが検出した変異である。組Bは候補の弱さ、段の接続、または設計が名指しする変異であり、基点で検出された場合も組Bを優先する。',
              '各変異は1つずつ適用する。同じ誤りを2つの箇所へ入れるパッチは1つの変異として数える。',
              'ログのエラーは終了コードだけでは検出としない。無変異で指定テストが通り、変異下でも指定テストが実行され、そのテスト名が `FAILED` になった場合だけを検出とする。',
              '予定テスト名はフェーズ2での担当を示し、このフェーズで新しいテストは追加していない。', '',
              f'パス略号：`S/`＝`{S}`、`A/`＝`{A}`、`T/`＝`{T}`、`N/`＝`{N}`、`P/`＝`{P}`、`C/`＝`{C}`。', '',
              '## 再現手順', '',
              '基点の作業ツリーで `python3 docs/measurements/test-granularity-fixes/test-granularity-fixes-phase0/search-eval/run.py` を実行する。候補または変異IDで絞れる。',
              '`--prepare` はパッチの生成だけ、`--resume` は記録済みの検出と生存を飛ばす。',
              'コマンドごとに `CARGO_BUILD_JOBS=2`、`RUST_TEST_THREADS=2`、`nice -n 10`、`--exact --test-threads=2` を使う。',
              'minaseのライブラリでは `search-stats,tuning` を有効にし、調整係数は `MINASE_TUNING_TEST_CHILD` が選ぶ既存の隔離シナリオだけを実行する。',
              '最初のGP07-A1、GP07-A2、GP07-B1は通常のtestプロファイル、残りはコンパイルの負荷を抑えるため最適化なし、デバッグ情報なしのtestプロファイルを使った。',
              '各パッチの後に逆適用し、`git diff --exit-code` と `git status --short` で復元を確かめる。', '',
              '## 候補ごとの件数', '', '| 候補 | 組A | 組B | 検出 | 生存 | 適用不可 | 未確定 |',
              '|---|---:|---:|---:|---:|---:|---:|']
    all_groups, all_outcomes = Counter(), Counter()
    issues = []
    for group, rows in definitions.items():
        memberships = Counter(mid.split('-')[1][0] for mid, *_ in rows)
        outcomes = Counter(observations[mid][0] for mid, *_ in rows)
        count_unresolved = len(rows) - sum(outcomes[code] for code in ('検出', '生存', '適用不可'))
        output.append(f'| {group} | {memberships["A"]} | {memberships["B"]} | {outcomes["検出"]} | {outcomes["生存"]} | {outcomes["適用不可"]} | {count_unresolved} |')
        all_groups.update(memberships)
        all_outcomes.update(outcomes)
        if not (memberships['A'] and memberships['B']):
            issues.append(group + ': missing A or B')
        if count_unresolved:
            issues.append(group + ': unresolved result(s)')
        for mid, *_ in rows:
            if '-A' in mid and observations[mid][0] == '生存':
                issues.append(mid + ': A survived')
            if observations[mid][0] in ('検出', '生存') and not all(
                (OUT / folder / (mid + extension)).is_file()
                for folder, extension in (('patches', '.patch'), ('logs', '.log'))
            ):
                issues.append(mid + ': missing patch or log')
    unsettled = len(observations) - sum(all_outcomes[code] for code in ('検出', '生存', '適用不可'))
    output.append(f'| 合計 | {all_groups["A"]} | {all_groups["B"]} | {all_outcomes["検出"]} | {all_outcomes["生存"]} | {all_outcomes["適用不可"]} | {unsettled} |')
    notes_path = OUT / 'notes.md'
    notes = notes_path.read_text().strip() if notes_path.exists() else ''
    for group, rows in definitions.items():
        output.extend(['', f'## {group}', '', '基点で実行するテスト：', ''])
        for location, _, features, scenario in selections[group]:
            output.append(f'- `{location}`' + (f'（`{features}`、`{scenario}`）' if scenario != '-' else ''))
            for helper in TUNING_TARGETS.get(scenario, ()):
                output.append(f'  - 対象の呼び出し：`{helper}`')
        scopes = list(dict.fromkeys(location for _, location, *_ in rows))
        output.extend(['', '判断のある段と接続：' + '、'.join(f'`{part}`' for loc in scopes for part in loc.split('、')) + '。', ''])
        if group == 'GS02':
            output.extend([
                '点検の案は3人と4人の容量の一致を挙げるが、基点の `history_tables_new_and_clear_use_stockfish_initial_values` は両表の1、2、3、4人分の絶対エントリ数を既に検査する。',
                '組B1の定数化は設計書が名指しするため、基点で検出されても組Bに置く。基準エントリ数そのものへの変異は組A4に置く。',
                '組B2とB3は、切り出した容量計算を片方のコンストラクタが通らない場合に対応する。計算のテストとは別に、その表だけを3人分作り、基準の4倍のエントリ数を検査する。',
                '3人分の位置補正表の値配列は `65,536 × 4 × 2色 × 5区分 × 2 B = 5,242,880 B`（5 MiB）。',
                '3人分のpawn履歴の値配列は `1,024 × 4 × 2色 × 29駒種 × 144升 × 2 B = 68,419,584 B`（65.25 MiB）。',
                'いずれも `AtomicI16` の値配列だけの計算値であり、実測の最大常駐メモリではない。', '',
            ])
        output.extend(['| 変異ID | 箇所（ファイルと関数） | 置き換え | パッチ | 変更後の担当テスト（予定） | 準備しない資源 | 変更前の結果 |',
                       '|---|---|---|---|---|---|---|'])
        for mid, location, replacement, owner, forbidden in sorted(rows, key=lambda r: (r[0].split('-')[1][0], int(r[0][r[0].index('-') + 2:]))):
            marker, result = observations[mid]
            log = OUT / 'logs' / (mid + '.log')
            patch = OUT / 'patches' / (mid + '.patch')
            patch_ref = f'[`{patch.name}`](patches/{patch.name})' if patch.exists() else 'なし'
            log_ref = f'[{marker}](logs/{log.name})' if log.exists() else marker
            place = '、'.join(f'`{part}`' for part in location.split('、'))
            output.append(f'| `{mid}` | {place} | {replacement} | {patch_ref} | `{owner}` | {forbidden} | {log_ref}' + (f'（{result}）' if result else '') + ' |')
    if notes:
        output.extend(['', notes])
    (OUT / 'mutations.md').write_text('\n'.join(output) + '\n')
    print(f'A={all_groups["A"]} B={all_groups["B"]}; ' + '; '.join(f'{k}={v}' for k, v in all_outcomes.items()))
    if issues:
        print('\n'.join(issues), file=sys.stderr)
    return bool(issues)


if __name__ == '__main__':
    sys.exit(main())
