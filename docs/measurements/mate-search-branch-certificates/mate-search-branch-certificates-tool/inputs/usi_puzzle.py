#!/usr/bin/env python3
"""Export a replay-verified JCSA upper-bound line as an SFEN and USI moves."""

import argparse
import csv
import json
from pathlib import Path


def select_id(rows, problem, path):
    matches = [row for row in rows if row['id'] == problem]
    if len(matches) != 1:
        raise ValueError(f'{path}: expected exactly one row for {problem!r}, got {len(matches)}')
    record, = matches
    return record


def write_puzzle(records, problem, sfen_source, out):
    try:
        rows = json.loads(records.read_text(encoding='utf-8'))['records']
        record = select_id(rows, problem, records)
        if record.get('replay_verified') is not True or record['rules'] != 'JCSA':
            raise ValueError(f'{records}: {problem}: expected a replay-verified JCSA line')
        moves = record['moves']
        if not isinstance(moves, list) or not moves or any(
                not isinstance(move, str) or not move or any(map(str.isspace, move))
                for move in moves):
            raise ValueError(f'{records}: {problem}: expected a nonempty list of USI moves')
        upper = None
        for stage in record['stages']:
            if stage['name'] in ('exists', 'upper'):
                upper = stage['plies']
        if type(upper) is not int or upper != len(moves):
            raise ValueError(f'{records}: {problem}: last exists/upper stage must report {len(moves)} plies')
    except (AttributeError, KeyError, TypeError) as exc:
        raise ValueError(f'{records}: malformed record: {exc}') from exc

    try:
        if sfen_source.suffix == '.json':
            # This source contains one diagram; its original ID is not the measurement ID.
            sfen = json.loads(sfen_source.read_text(encoding='utf-8'))['sfen']
        elif sfen_source.suffix == '.csv':
            with sfen_source.open(encoding='utf-8', newline='') as stream:
                sfen = select_id(csv.DictReader(stream, strict=True), problem, sfen_source)['sfen']
        else:
            raise ValueError(f'{sfen_source}: expected a .json or .csv SFEN source')
    except (KeyError, TypeError) as exc:
        raise ValueError(f'{sfen_source}: malformed SFEN source: {exc}') from exc
    if not isinstance(sfen, str) or not sfen.strip() or sfen.splitlines() != [sfen]:
        raise ValueError(f'{sfen_source}: expected a nonempty single-line SFEN')

    with out.open('x', encoding='utf-8', newline='\n') as stream:
        stream.write(sfen + '\n')
        for move in moves:
            stream.write(move + '\n')
    return len(moves)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--records', required=True, type=Path)
    parser.add_argument('--id', required=True)
    parser.add_argument('--sfen-source', required=True, type=Path)
    parser.add_argument('--out', required=True, type=Path)
    args = parser.parse_args()
    try:
        print(write_puzzle(args.records, args.id, args.sfen_source, args.out))
    except (OSError, ValueError, csv.Error) as exc:
        parser.error(str(exc))


if __name__ == '__main__':
    main()
