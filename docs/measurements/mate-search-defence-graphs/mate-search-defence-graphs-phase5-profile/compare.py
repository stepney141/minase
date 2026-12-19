#!/usr/bin/env python3
import argparse
import ast
import json
from pathlib import Path


def check_counts(path, expanded):
    lines = path.read_text().splitlines()
    fields = {}
    regions = set()
    for line in lines:
        kind, rest = line.split(' ', 1)
        if kind == 'phase5-region':
            region, rest = rest.split(' ', 1)
            r = dict(item.split('=', 1) for item in rest.split())
            if int(r['legal']) != sum(int(r[key]) for key in
                                      ('escaping_ongoing', 'capturable_ongoing', 'terminal')):
                raise ValueError(f'{path}: inconsistent reply partition for {region}')
            regions.add(region)
        elif kind in ('phase5-length', 'phase5-capacity'):
            fields[kind] = ast.literal_eval(rest)
        else:
            fields[kind] = {key: int(value) for key, value in
                            (item.split('=', 1) for item in rest.split())}
    lens = fields['phase5-length']
    sizes = fields['phase5-capacity']
    core = fields['phase5-dfpn']
    advice = fields['phase5-advice']
    if regions != {'dfpn', 'verifier'} or sum(lens.values()) != expanded:
        raise ValueError(f'{path}: incomplete accounting of regions or expansions')
    if sum(count for length, count in lens.items() if length) != core['first_allocations']:
        raise ValueError(f'{path}: first allocations do not match nonempty expansions')
    if sum(sizes.values()) != core['first_allocations'] + core['reallocations']:
        raise ValueError(f'{path}: capacity changes do not match allocations')
    if advice['clones'] > advice['calls'] or core['capture_probes_positive'] > core['capture_probes']:
        raise ValueError(f'{path}: inconsistent lookup or royal-capture count')


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument('output', type=Path)
    args = parser.parse_args()
    keys = ('verified', 'core', 'verification', 'reason', 'visits', 'nodes',
            'research_nodes', 'verifier_positions', 'store_failures', 'researches',
            'contradictions', 'reuses', 'checkmate', 'moves', 'checkmate_sha256')

    def read(case, mode):
        record = json.loads((args.output / f'{case}.{mode}.json').read_text())
        return {key: record[key] for key in keys}

    for case in ('a', 'b', 'sm48', 'kh37', 'kh31', 'kh26', 'kh62'):
        counts = read(case, 'counts')
        check_counts(args.output / f'{case}.counts.txt', int(counts['nodes']))
        modes = ('base', 'perf') if case == 'a' else ('perf',)
        for mode in modes:
            other = read(case, mode)
            mismatches = {key: (other[key], counts[key]) for key in keys if other[key] != counts[key]}
            if mismatches:
                raise ValueError(f'{case} {mode} vs counts: {mismatches}')
        print(f'{case}: {" = ".join((*modes, "counts"))}; visits={counts["visits"]}; '
              f'verified={counts["verified"]}; line_length={counts["moves"]}')


if __name__ == '__main__':
    main()
