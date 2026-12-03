#!/usr/bin/env python3
"""測定の生データから主エージェントへ渡す表を作る。"""
from collections import Counter
import json
from pathlib import Path

HERE = Path(__file__).resolve().parent


def test_names(names):
    return '、'.join(f'`{name}`' for name in names) if names else '失敗なし'


def row(*cells):
    print('| ' + ' | '.join(cells) + ' |')


def begin_table(*titles):
    row(*titles)
    row(*('---' for _ in titles))


def code_block(path, lang='text'):
    print(f'```{lang}\n{path.read_text().rstrip()}\n```')


def report_changes(mutations):
    previous_baseline, *previous = map(
        json.loads, (HERE / 'previous' / 'results.jsonl').read_text().splitlines())
    by_id = {item['id']: item for item in previous}
    assert by_id.keys() == {item['id'] for item in mutations}
    print(f"## 前回の測定（`{previous_baseline['commit']}`）との差\n")
    changes = []
    for item in mutations:
        before = by_id[item['id']]
        for scope, old, new in [
            ('全体', before, item),
            ('担当のみ', before.get('exact'), item.get('exact')),
        ]:
            if old is None or new is None:
                assert old is new is None
                continue
            old_failed = set(old.get('failed', []))
            new_failed = set(new.get('failed', []))
            if old['status'] != new['status'] or old_failed != new_failed:
                changes.append((f"`{item['id']}`", scope, f"{old['status']} → {new['status']}",
                                test_names(sorted(new_failed - old_failed)) if new_failed - old_failed else 'なし',
                                test_names(sorted(old_failed - new_failed)) if old_failed - new_failed else 'なし'))
    if changes:
        begin_table('変異', '実行範囲', '前回 → 今回', '今回新たに失敗したテスト', '今回失敗しなかったテスト')
        for change in changes:
            row(*change)
    else:
        print('81件すべてで、結果と失敗したテストの名前は前回と同じだった。')
    print()


def main():
    baseline, *mutations = map(json.loads, (HERE / 'results.jsonl').read_text().splitlines())
    clean = json.loads((HERE / 'clean-measurements.json').read_text())
    fixed = [item for item in mutations if item['code'] == 'phase0']
    historical = [item for item in mutations if 'route' in item]
    assert baseline['id'] == 'baseline' and baseline['status'] == '生存'
    assert len(fixed) == 15 and len(historical) == 66
    assert all(item['commit'] == baseline['commit'] for item in mutations)
    assert len({item['id'] for item in mutations}) == 81
    tests = sorted(baseline['passed'])
    assert all(sorted(item['passed'] + item['failed']) == tests
               for item in fixed + [item for item in historical if item['route'] == '到達'])
    required = [item for item in fixed if item['owner']]
    survivors = [item for item in historical if item['route'] == '到達' and item['status'] == '生存']
    missed = [item for item in required if item['exact']['status'] != '検出']
    print('# 規則の組どうしの関係を検査するテストの変異測定\n')
    print(f"対象はコミット `{baseline['commit']}` の `minase-core` である。")
    print(f"最初に変異なしで関係のテストを実行し、{len(baseline['passed'])}件すべて通過した。")
    print('各変異は同じコミットを `git archive` で展開した先に1つずつ当てた。')
    print('実行後は `git apply -R` で戻し、変更したファイルが元とバイト単位で等しいことを検査した。\n')
    print('```console\n$ PYTHONDONTWRITEBYTECODE=1 python3 docs/measurements/rule-code-relation-tests/rule-code-relation-tests-phase4/run_relations.py\n```\n')
    print('スクリプトは `CARGO_BUILD_JOBS=3` と `RUST_TEST_THREADS=3` を設定した。')
    print('無変異および変異ごとの全体実行は `nice -n 10 cargo test -p minase-core --lib movegen::tests::relations -- --test-threads=3` で絞った。')
    print('担当のテストは同コマンドでフィルタを表中の完全名に替え、`--exact` を追加して単独で実行した。')
    print('個別のコマンドと出力は `logs/`、機械可読な結果は `results.jsonl` にある。\n')
    print('## 実行環境\n')
    code_block(HERE / 'environment.log', 'console')
    print()
    print('## 件数\n')
    begin_table('群', '検出', '生存', '未実行', '適用不可')
    for label, items in [('組合せの14個（担当のテストだけ）', [item['exact'] for item in required]),
                         ('組合せの14個（関係のテスト全体）', required),
                         ('陰性対照（関係のテスト全体）', [item for item in fixed if not item['owner']]),
                         ('元の66個（関係のテスト全体）', historical)]:
        counts = Counter(item['status'] for item in items)
        row(label, *(str(counts[key]) for key in ('検出', '生存', '未実行', '適用不可')))
    print(f"\n担当のテストが検出しなかった変異：{'、'.join(item['id'] for item in missed) or 'なし'}。")
    new_only = sum(item['id'] != 'M09' and item['status'] == '検出' for item in required)
    print(f'フェーズ0で既存のテストが検出しなかった13個のうち、新しいテストは{new_only}個を検出した。')
    print(f"「到達」と分類した変異は{sum(item['route'] == '到達' for item in historical)}個で、生存した変異は{'、'.join(item['id'] for item in survivors) or 'なし'}。\n")
    report_changes(mutations)
    print('## 組合せの変異と陰性対照\n')
    begin_table('変異', '担当のテスト（`--exact`）', '担当の結果', '関係のテスト全体', '全体実行で失敗したテスト')
    for item in fixed:
        row(f"`{item['id']}`", test_names([item['owner']]) if item['owner'] else 'なし',
            item['exact']['status'] if item['exact'] else '対象外', item['status'], test_names(item['failed']))
    print('\n担当テストの最初の失敗の抜粋は `fixed-diagnostics.log` にある。')
    print('M01〜M14の担当テストで最初に失敗したアサーションの文は前回と同じだった。')
    print('フェーズ0の変異表に記された入力とは異なる入力で先に失敗した場合も、上の表では担当テストの終了結果を記録した。')
    print('N01が除くのは取らない跳びで、比べる規則の組から同じ着手が消える。')
    print('名指しの跳びは捕獲なので、この陰性対照では失われない。')
    print('\n## 元の66個の変異\n')
    print('経路と未実行の根拠はフェーズ0の `baseline-results.md` から転記した。')
    print('置き換えが適用できない4個も実行していない。\n')
    begin_table('変異', '規則コード', '関係の経路', '結果', '失敗したテスト名または到達しない根拠')
    for item in historical:
        row(f"`{item['id']}`", item['code'], item['route'], item['status'],
            item['reason'] if 'reason' in item else test_names(item['failed']))
    timing = clean['timing']
    print('\n## 1スレッドの追加実行時間\n')
    print(f"無変異の最初の `cargo test` を測定から除き、その実行と同じテストバイナリ `{Path(timing['executable']).name}` を直接起動した。")
    print(f"`RUST_TEST_THREADS=1` と `nice -n 10` を指定し、各回で `{timing['control_filter']}`（0件）、続いて `{timing['filter']}`（{timing['test_count']}件）を実行した。")
    print('単調時計で起動から終了までを測り、実行0件の時間を引いた。\n')
    begin_table('回', '関係のテスト（秒）', '0件（秒）', '差（秒）')
    for index, sample in enumerate(timing['samples'], 1):
        row(str(index), *(f'{sample[key]:.6f}' for key in ('selected', 'control', 'difference')))
    print(f"\n差の中央値は **{timing['median']:.6f}秒**、最大は **{timing['max']:.6f}秒**。")
    previous_timing = json.loads((HERE / 'previous' / 'clean-measurements.json').read_text())['timing']
    print(f"前回は中央値{previous_timing['median']:.6f}秒、最大{previous_timing['max']:.6f}秒だった。")
    print('両方とも共有機で実行したため、この差から変更の速度への影響は判定しない。')
    if timing['max'] <= 5:
        print('5回とも設計書の上限である5秒以内だった。')
    print(f"\n```text\n測定前の uptime: {timing['uptime_before']}\n測定後の uptime: {timing['uptime_after']}\n```")
    print('\n## 表示件数の比較\n')
    print('`nice -n 10 cargo test -p minase-core --lib movegen::tests::relations -- --show-output --test-threads=3` を2回実行した。')
    print(f"関係ごとの表示は空でなく、数を表示する{clean['displays']['line_count']}行が並べ替え後に一致した。")
    print('前回の表示に対し、L-Gには局面と着手の行数、P-Aの合法手の層には成る着手の数、T-A〜T-Cには局面数と差の出た着手数の欄が加わった。')
    print('両方の出力を `logs/show-output-{1,2}.log`、抽出して並べ替えた行を `counts-{1,2}.txt` に保存した。\n')
    code_block(HERE / 'counts-1.txt')
    print('\n## `grep` の結果\n')
    grep = clean['grep']
    assert not grep['forbidden_matches']
    relation_matches = [line for line in grep['promotion_matches'] if '/tests/relations/' in line]
    assert relation_matches and all('/tests/relations/promotion.rs:' in line for line in relation_matches)
    print('新しい関係モジュールでは、禁止した3関数に一致する行がなく、`promotion_choice_for` は `relations/promotion.rs` にだけあった。')
    print('全crateに範囲を広げると、`minase` の既存のインラインテスト（`see.rs` の `#[cfg(test)]` 以下）にも呼び出しがあった。')
    print('この2箇所は新しい関係モジュールの検査対象外である。\n')
    code_block(HERE / 'grep.log', 'console')
    code_block(HERE / 'grep-inline.log', 'console')
    print('\n## 作業ツリー\n')
    status = (HERE / 'git-status.log').read_text().strip()
    print('```console\n$ git status --short')
    if status:
        print(status)
    print('```')
    if not status:
        print('\n出力は空で、追跡ファイルに変更はない。')


if __name__ == '__main__':
    main()
