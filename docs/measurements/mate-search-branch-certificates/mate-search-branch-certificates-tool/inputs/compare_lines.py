#!/usr/bin/env python3
"""Compare two lines and their branch lists at the same ply numbers."""

import argparse
import csv
import json
import re
from itertools import zip_longest
from pathlib import Path


MOVE = re.compile(r'[0-9]+,[0-9]+,[0-9]+,[01]')


def rows(path, extra):
    with path.open(encoding='utf-8') as stream:
        for number, text in enumerate(stream, 1):
            where = f'{path}:{number}'
            try:
                row = json.loads(text)
            except json.JSONDecodeError as exc:
                raise ValueError(f'{where}: {exc.msg}') from exc
            if not isinstance(row, dict) or not {'ply', 'move', extra} <= row.keys():
                raise ValueError(f'{where}: expected ply, move and {extra} fields')
            ply, move = row['ply'], row['move']
            if type(ply) is not int or ply < 1:
                raise ValueError(f'{where}: expected a positive integer ply')
            if not isinstance(move, str) or MOVE.fullmatch(move) is None:
                raise ValueError(f'{where}: expected a move in CSV notation')
            yield where, ply, move, row[extra]


def load_line(path):
    line = []
    for where, ply, move, position in rows(path, 'position'):
        if ply != len(line) + 1:
            raise ValueError(f'{where}: expected ply {len(line) + 1}, got {ply}')
        if not isinstance(position, str) or not position.strip():
            raise ValueError(f'{where}: expected a nonempty position')
        line.append((position, move))
    return line


def load_branches(path, plies):
    branches = set()
    for where, ply, move, deadline in rows(path, 'deadline_ply'):
        if ply > plies:
            raise ValueError(f'{where}: ply {ply} is absent from the corresponding line')
        if type(deadline) is not int or deadline < 0:
            raise ValueError(f'{where}: expected a nonnegative integer deadline_ply')
        key = ply, move
        if key in branches:
            raise ValueError(f'{where}: duplicate branch {key}')
        branches.add(key)
    return branches


def compare_files(line_a_path, list_a_path, line_b_path, list_b_path, out_csv=None):
    line_a, line_b = load_line(line_a_path), load_line(line_b_path)
    branches_a = load_branches(list_a_path, len(line_a))
    branches_b = load_branches(list_b_path, len(line_b))
    positions_match = set()
    same_move_count = 0
    first_mismatch = None
    different_moves = []
    a_in_b, b_in_a = [], []
    for ply, (a, b) in enumerate(zip_longest(line_a, line_b), 1):
        # An unmatched tail has no matching position, but no paired move to compare.
        if a != b and first_mismatch is None:
            first_mismatch = ply
        if a is None or b is None:
            continue
        position_a, move_a = a
        position_b, move_b = b
        if move_a != move_b:
            different_moves.append(ply)
        if position_a == position_b:
            positions_match.add(ply)
            if move_a == move_b:
                same_move_count += 1
            else:
                if (ply, move_a) in branches_b:
                    a_in_b.append(dict(ply=ply, move=move_a))
                if (ply, move_b) in branches_a:
                    b_in_a.append(dict(ply=ply, move=move_b))

    summary = dict(
        plies_a=len(line_a), plies_b=len(line_b),
        position_and_move_match=same_move_count,
        position_only_match=len(positions_match) - same_move_count,
        position_mismatch=max(len(line_a), len(line_b)) - len(positions_match),
        first_mismatch_ply=first_mismatch, different_move_plies=different_moves,
        branches_a=len(branches_a), branches_b=len(branches_b), common_branches=0,
        only_a=[], only_b=[], line_a_in_branches_b=a_in_b, line_b_in_branches_a=b_in_a,
    )

    def correspondence():
        for ply, move in sorted(branches_a | branches_b):
            key = ply, move
            in_a, in_b = key in branches_a, key in branches_b
            same_position = ply in positions_match
            if same_position and in_a and in_b:
                summary['common_branches'] += 1
            else:
                # The same notation at different positions denotes two unmatched branches.
                if in_a:
                    summary['only_a'].append(dict(ply=ply, move=move))
                if in_b:
                    summary['only_b'].append(dict(ply=ply, move=move))
            yield ply, move, in_a, in_b, same_position

    if out_csv is not None:
        with out_csv.open('x', encoding='utf-8', newline='') as stream:
            writer = csv.writer(stream)
            writer.writerow(('ply', 'move', 'in_a', 'in_b', 'position_match'))
            writer.writerows(correspondence())
    else:
        for _ in correspondence():
            pass
    return summary


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    for flag in ('line-a', 'list-a', 'line-b', 'list-b'):
        parser.add_argument(f'--{flag}', required=True, type=Path)
    parser.add_argument('--out-csv', type=Path)
    args = parser.parse_args()
    try:
        summary = compare_files(args.line_a, args.list_a, args.line_b, args.list_b, args.out_csv)
    except (OSError, ValueError, csv.Error) as exc:
        parser.error(str(exc))
    print(json.dumps(summary))


if __name__ == '__main__':
    main()
