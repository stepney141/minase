import collections
import csv
import json
import re
from pathlib import Path

root = Path(__file__).resolve().parent
pattern = re.compile(r'^\s*#(?P<inner>!)?\[(?:cfg_attr\((?P<condition>not\([^\n]+?\)),\s*)?(?P<kind>allow|expect)\(\s*(?P<lint>(?:clippy::)?\w+)(?:,\s*reason\s*=\s*"(?P<reason>[^"\n]+)"\s*)?\)\)?\](?:\s*//\s*(?P<comment>[^\n]+))?', re.M)

def diagnostics(mode, config):
    with (root / f'{mode}-{config}.jsonl').open() as log:
        for line in log:
            if line.startswith('{'):
                message = json.loads(line)
                if message['reason'] == 'compiler-message':
                    yield message

def failure_targets(config):
    located = collections.defaultdict(list)
    for event in diagnostics('expect', config):
        msg = event['message']
        if (msg['code'] or {}).get('code') != 'unfulfilled_lint_expectations':
            continue
        span, = [s for s in msg['spans'] if s['is_primary']]
        target = event['target']
        located[span['file_name'], span['line_start']].append((target['kind'][0], target['name']))
    return located

failures = {c: failure_targets(c) for c in 'abcd'}
rows = []
for source in sorted((root / 'tree/crates').rglob('*.rs')):
    relative = source.relative_to(root / 'tree').as_posix()
    text = source.read_text()
    for match in pattern.finditer(text):
        kind, lint, condition, reason, comment = (match[x] for x in ('kind', 'lint', 'condition', 'reason', 'comment'))
        start = match.start() + len(match[0]) - len(match[0].lstrip())
        line = text.count('\n', 0, start) + 1
        preceding = text.splitlines()[line - 2:line - 1] if line > 1 else []
        prior = re.match(r'^\s*//[/!]?[ \t]*(.+)', preceding[0]) if preceding else None
        inner = bool(match['inner'])
        tail = text[match.end():].splitlines()
        item = source.name + ' のモジュール全体' if inner else next(s.strip() for s in tail if s.strip() and not s.strip().startswith(('#', '//')))
        targets = {'a': True, 'b': '/tests/' not in relative, 'c': '/minase-trainer/' not in relative and condition != 'not(feature = "tuning")', 'd': '/minase-trainer/' not in relative}
        states = []
        for config, applies in targets.items():
            warning = failures[config].pop((relative, line), [])
            if not applies:
                assert not warning, (config, relative, line, warning)
                states.append('対象外')
            elif not warning:
                states.append('充足')
            else:
                unit, name = warning[0]
                if unit == 'test':
                    names = ', '.join(sorted(n for _, n in warning))
                    which = f'統合テスト: {names}'
                elif '/alphabeta/tests/' in relative:
                    assert len(warning) == 1 and unit == 'lib'
                    which = f'{name} (lib test)'
                else:
                    assert len(warning) == (1 if config == 'b' else 2), (config, relative, line, warning)
                    which = f'{name} ({unit})' if config == 'b' else f'{name} ({unit}, {unit} test)'
                states.append(f'未充足 ({which})')
        seen = {s.split()[0] for s in states} - {'対象外'}
        category = ('既存expect' if kind == 'expect' else 'すべて未充足' if seen == {'未充足'} else 'すべて充足' if seen == {'充足'} else '混在(内側)' if inner else '混在(外側)')
        rows.append((relative, line, item, kind, lint, '内側' if inner else '外側', condition or 'なし', reason or 'なし', comment or '', prior[1] if prior else '', *states, category))
assert all(not remaining for remaining in failures.values()), failures
assert collections.Counter(row[3] for row in rows) == {'allow': 54, 'expect': 1}
with (root / 'suppressions.tsv').open('w') as output:
    tsv = csv.writer(output, delimiter='\t', lineterminator='\n')
    tsv.writerow(('ファイル', '行', '対象項目', '元の属性', 'lint', '位置', '属性の条件', '属性内の理由', '行末コメント', '直前コメント（API説明も含む）', 'a', 'b', 'c', 'd', '分類'))
    tsv.writerows(rows)
with (root / 'classification.md').open('w') as output:
    for category in ('すべて未充足', 'すべて充足', '混在(外側)', '混在(内側)', '既存expect'):
        group = [r for r in rows if r[-1] == category]
        print(f'### {category}（{len(group)}件）\n', file=output)
        for file, line, item, _, lint, *_ in group:
            print(f'- `{file}:{line}` `{item}` (`{lint}`)', file=output)
        print(file=output)
