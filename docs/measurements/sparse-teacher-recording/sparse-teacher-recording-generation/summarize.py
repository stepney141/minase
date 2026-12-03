#!/usr/bin/env python3
"""候補の教師の生成ログを番号順に読み、ノード数の累積が目標に初めて達した番号jと、番号0からjまでの集計を出す。

使い方: python3 summarize.py <data/sparse-teacher-recording> <目標のノード数>
生成ログは、実行ディレクトリ gen1-*/gen-1/logs/book-<i>.log の最後の完了要約を読む。
同じ番号の本が複数の実行ディレクトリにあれば止まる。
"""

import json
from pathlib import Path
import re
import sys

KEYS = ('games_completed', 'games_discarded_max_ply', 'win_reason_royal_capture', 'win_reason_bare_king',
        'win_reason_evaluation_adjudication', 'draw_reason_repetition', 'draw_reason_bare_king', 'rejected_openings',
        'searched_positions', 'searched_positions_full', 'searched_positions_cheap', 'searched_positions_opening',
        'searched_nodes_total', 'searched_nodes_full', 'searched_nodes_cheap', 'searched_nodes_opening',
        'recordable_positions', 'recorded_positions', 'excluded_mate_band', 'excluded_check', 'excluded_tactical',
        'excluded_repetition', 'total_plies')


def summary(path: Path) -> dict[str, int]:
    text = re.split(r'^summary:[ \t]*$', path.read_text(), flags=re.MULTILINE)[-1]
    fields = {}
    for line in text.splitlines():
        key, separator, value = line.partition(':')
        if separator and key.strip() in KEYS:
            fields[key.strip()] = int(float(value))
    return fields


def main(argv: list[str]) -> int:
    root, target = Path(argv[0]), int(argv[1])
    books: dict[int, tuple[str, dict[str, int]]] = {}
    for path in sorted(root.glob('gen1-*/gen-1/logs/book-*.log')):
        number = int(path.stem.split('-')[1])
        if number in books:
            raise SystemExit(f'番号{number}の本が複数あります')
        books[number] = (path.parent.parent.parent.name, summary(path))
    cumulative, j = 0, None
    for number in range(max(books) + 1):
        if number not in books:
            raise SystemExit(f'番号{number}の本がありません')
        previous = cumulative
        cumulative += books[number][1]['searched_nodes_total']
        if cumulative >= target:
            j = number
            break
    if j is None:
        raise SystemExit(f'目標に届きません: {cumulative} < {target}')
    used = [books[number][1] for number in range(j + 1)]
    totals = {key: sum(book.get(key, 0) for book in used) for key in KEYS}
    machines: dict[str, int] = {}
    for number in range(j + 1):
        machines[books[number][0]] = machines.get(books[number][0], 0) + 1
    print(json.dumps({'j': j, 'cumulative_before_j': previous, 'cumulative_through_j': cumulative,
                      'target': target, 'books_used': j + 1, 'books_unused': sorted(set(books) - set(range(j + 1))),
                      'machines': machines, 'totals': totals}, indent=2, ensure_ascii=False))
    return 0


if __name__ == '__main__':
    sys.exit(main(sys.argv[1:]))
