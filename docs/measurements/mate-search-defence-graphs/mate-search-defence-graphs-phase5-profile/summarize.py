#!/usr/bin/env python3
import argparse
from collections import Counter
import csv
from functools import lru_cache
import json
import os
from pathlib import Path
import re
import subprocess

EVENT = 'cpu_core/cycles,period=8000009/u:'
SAMPLE = re.compile(r'^ *(\d+) ' + re.escape(EVENT) + r' *(.*)$')
FRAME = re.compile(r'^([\da-f]+) (.*) \((.*?)(?:\+0x([\da-f]+))?\)$')
INSTRUCTION = re.compile(r'^\s*([\da-f]+):\s+(.*)$')
ADVICE = '<minase::search::mate::dfpn::Dfpn as minase::search::mate::verifier::Advice>::lookup'

CATEGORIES = ('reverse_attacks', 'move_generation', 'position_update', 'position_clone',
              'position_update_or_clone', 'expand_child_alloc', 'expand_child_free',
              'tt_lookup', 'advice_lookup')
CEILINGS = ('evasion_generation', 'batch_capture', 'attack_recalculation',
            'expand_child_alloc', 'reversible_advice')


def call(command, **kwargs):
    return subprocess.run(command, check=True, text=True,
                          env=os.environ | {'DEBUGINFOD_URLS': '', 'LC_ALL': 'C'}, **kwargs).stdout


def parse_frame(line):
    match = FRAME.fullmatch(line.strip())
    if match is None:
        raise ValueError(f'Unrecognized frame: {line!r}')
    _, name, dso, offset = match.groups()
    return name, dso, int(offset, 16) if offset is not None else None


def load(data):
    command = ['perf', 'script', '-i', str(data), '--no-inline', '-F', 'tid,event,ip,sym,dso,dsoff']
    samples = []
    for block in call(command, stdout=subprocess.PIPE).strip().split('\n\n'):
        rows = block.splitlines()
        match = SAMPLE.fullmatch(rows[0])
        if match is None or match[2]:
            raise ValueError(f'Unrecognized sample header: {rows[0]!r}')
        samples.append((int(match[1]), tuple(map(parse_frame, rows[1:]))))
    return samples


@lru_cache(maxsize=None)
def executable_segments(engine):
    segments = []
    for line in call(['readelf', '-lW', str(engine)], stdout=subprocess.PIPE).splitlines():
        fields = line.split()
        if fields and fields[0] == 'LOAD' and 'E' in fields[6:-1]:
            start, virtual, _, size = (int(value, 16) for value in fields[1:5])
            segments.append((start, start + size, virtual - start))
    return segments


@lru_cache(maxsize=None)
def advice_return_offsets(engine):
    # A frameless libc leaf omits its immediate caller in an FP chain. When the caller's
    # caller returned from a direct call to Advice::lookup, the skipped routine is known:
    # the disassembly must show that its only external library call is memcpy.
    command = ['objdump', '-dC', '--no-show-raw-insn']
    body = call([*command, f'--disassemble={ADVICE}', str(engine)], stdout=subprocess.PIPE)
    external = {m[1] for line in body.splitlines()
                if (m := re.search(r'\bcall\s+.*<([^>]*@GLIBC_[^>]*)>', line))}
    if not external or any(not name.startswith('memcpy@') for name in external):
        raise ValueError(f'Cannot identify the Advice libc call: {external}')
    sites = set()
    pending = False
    assembly = call([*command, str(engine)], stdout=subprocess.PIPE)
    for line in assembly.splitlines():
        if not (match := INSTRUCTION.fullmatch(line)):
            continue
        if pending:
            virtual = int(match[1], 16)
            for start, end, delta in executable_segments(engine):
                if start <= virtual - delta < end:
                    sites.add(virtual - delta)
                    break
        pending = match[2].startswith('call') and match[2].endswith(f'<{ADVICE}>')
    if not sites:
        raise ValueError('No direct Advice return site found')
    return sites


def symbols(engine, offsets):
    # perf reports offsets in the file, while llvm-symbolizer expects the ELF virtual addresses.
    segments = executable_segments(engine)
    addresses = {}
    for offset in offsets:
        for start, end, delta in segments:
            if start <= offset < end:
                addresses[offset] = f'0x{offset + delta:x}'
                break
    text = call(['llvm-symbolizer', f'--obj={engine}', '--inlines', '--output-style=JSON'],
                input=''.join(address + '\n' for address in addresses.values()), stdout=subprocess.PIPE)
    result = {}
    for offset, line in zip(addresses, text.splitlines(), strict=True):
        rec = json.loads(line)
        if int(rec['Address'], 16) != int(addresses[offset], 16):
            raise ValueError(f'Unmatched address: {offset:x}')
        result[offset] = tuple((frame['FunctionName'], Path(frame['FileName']).name, frame['Line'])
                               for frame in rec['Symbol'] if frame['FunctionName'] != '??')
    return result


@lru_cache(maxsize=None)
def flags(frame):
    name, file, line = frame
    region = None
    if (name.startswith('<minase::search::mate::dfpn::Dfpn>') and '>::search' in name
            or name.startswith('<minase::search::mate::dfpn::Tree<')
            or name.startswith('<minase::search::mate::dfpn::Frame>')):
        region = 'dfpn'
    if (name.startswith(('minase::search::mate::verifier::verify',
                         '<minase::search::mate::verifier::Tree>',
                         '<minase::search::mate::verifier::Frame>',
                         '<minase::search::mate::verifier::UpperBound>'))):
        region = 'verifier'
    advice = (name.startswith('<minase::search::mate::dfpn::Dfpn as ')
              and '::Advice>::lookup' in name)
    if advice:
        region = 'verifier'
    expand = name.startswith('<minase::search::mate::dfpn::Tree<') and '>::expand' in name
    child_vec = 'minase::search::mate::dfpn::Child>' in name and name.startswith(
        ('<alloc::raw_vec::RawVec<', '<alloc::vec::Vec<', 'core::ptr::drop_in_place::<alloc::vec::Vec<'))
    allocated = child_vec and any(op in name for op in ('::grow', '::reserve', '::alloc'))
    freed = child_vec and ('::drop' in name or '::deallocate' in name)
    position = name.startswith('<minase_core::position::Position')
    reverse = (position and '>::attackers_to_by' in name
               or name.startswith(('minase_core::movegen::control::ordinary_attackers_to',
                                   'minase_core::movegen::control::sliding_attackers_to',
                                   'minase_core::movegen::control::special_attackers_to')))
    direct = name.startswith(('minase_core::movegen::gives_check::directly_attacks_royal',
                              'minase_core::movegen::gives_check::can_capture_all_royals'))
    movegen = name.startswith(('<minase_core::movegen::MoveGenerator>::generate_moves',
                               'minase_core::movegen::generate::',
                               'minase_core::movegen::expand::push_',
                               '<minase_core::game::referee::Game>::legal_moves'))
    update = position and any(f'::{op}' in name for op in
                              ('make_move_unchecked', 'make_move_with_captures_unchecked',
                               'unmake_move'))
    clone = ((position or name.startswith('<minase_core::game::referee::Game as '))
             and '::clone' in name)
    tt = name.startswith('<minase::search::mate::tt::Table>') and '>::lookup' in name
    clears = (name.startswith(('<minase::search::mate::tt::Table>',
                              '<minase::search::mate::reuse::ReuseTable>',
                              '<minase::search::mate::lower_bound::LowerBoundTable>'))
              and any(f'>::{op}' in name for op in ('advance', 'clear', 'new')))
    scope = name.startswith('<minase::search::mate::MateSolver>::solve_with_callbacks')
    return frozenset(key for key, matched in {
        'dfpn': region == 'dfpn', 'verifier': region == 'verifier', 'scope': scope,
        'clear': clears, 'expand': expand, 'reverse_attacks': reverse, 'direct': direct,
        'move_generation': movegen, 'position_update': update, 'position_clone': clone,
        'position_update_or_clone': update or clone, 'expand_child_alloc': allocated,
        'expand_child_free': freed,
        'tt_lookup': tt, 'advice_lookup': advice,
        'core_defense_probe': '>::can_capture_defending_royals' in name,
        'expand_generate': expand and file == 'dfpn.rs' and line == 444,
        'expand_alloc_call': expand and file == 'dfpn.rs' and line == 523,
        'advice_clone_call': advice and file == 'dfpn.rs' and line == 737,
        'advice_make_call': advice and file == 'dfpn.rs' and line == 738,
    }.items() if matched)


def report(raw, engine, output, name):
    data = raw / f'{name}.perf.data'
    report_path = output / f'{name}.perf-report.txt'
    with report_path.open('w') as stream:
        call(['perf', 'report', '-i', str(data), '--stdio', '--no-inline', '--children',
              '-g', 'none', '--sort', 'dso,symbol'], stdout=stream)
    with report_path.open() as stream:
        lost = next((int(line.partition(':')[2]) for line in stream
                     if line.startswith('# Total Lost Samples:')), None)
    if lost is None:
        raise ValueError(f'No sample loss metadata in {report_path}')
    samples = load(data)
    engine_path = str(engine)
    advice_sites = advice_return_offsets(engine)
    offsets = {offset for _, stack in samples for _, dso, offset in stack
               if dso == engine_path and offset is not None}
    libc_callers = {stack[1][2] for _, stack in samples
                    if len(stack) > 1 and Path(stack[0][1]).name == 'libc.so.6'
                    and stack[1][1] == engine_path and stack[1][2] is not None}
    inlines = symbols(engine, offsets | {offset - 1 for offset in libc_callers})
    if not inlines:
        raise ValueError(f'No inlined symbols found in {engine}')
    records = []
    recovered_advice_copies = 0
    for tid, stack in samples:
        logical = []
        for symbol, dso, offset in stack:
            sub = inlines.get(offset) if dso == engine_path else None
            logical.extend(sub or ((symbol, '', 0),))
        frame_flags = [flags(frame) for frame in logical]
        if (len(stack) > 1 and Path(stack[0][1]).name == 'libc.so.6'
                and stack[1][1] == engine_path and stack[1][2] is not None):
            offset = stack[1][2]
            skipped_advice = offset in advice_sites
            before_return = [flags(frame) for frame in inlines.get(offset - 1, ())]
            if skipped_advice or any('position_clone' in item for item in before_return):
                frame_flags[0] |= {'position_clone', 'position_update_or_clone'}
                frame_flags[1:1] = before_return
            if skipped_advice:
                frame_flags.insert(1, frozenset({'verifier', 'advice_lookup'}))
                recovered_advice_copies += 1
        regions = ('dfpn', 'verifier')
        region = next((candidate for item in frame_flags for candidate in regions if candidate in item),
                      'other')
        union = frozenset().union(*frame_flags)
        scope = region != 'other' or 'scope' in union
        records.append((tid, scope, region, union, frame_flags[0] if frame_flags else frozenset(),
                        stack[0][0] if stack else ''))
    worker_ids = {tid for tid, scope, *_ in records if scope}
    if len(worker_ids) != 1:
        raise ValueError(f'Expected exactly one mate search worker in {name}: {sorted(worker_ids)}')
    worker = next(iter(worker_ids))
    first = next(i for i, rec in enumerate(records) if rec[1])
    last = len(records) - next(i for i, rec in enumerate(reversed(records)) if rec[1])
    totals = Counter(total=len(records), lost=lost, threads=len({tid for tid, *_ in records}),
                     recovered_advice_copies=recovered_advice_copies)
    inclusive = Counter()
    self_time = Counter()
    ceilings = Counter()
    for i, (tid, scope, region, union, leaf, symbol) in enumerate(records):
        if tid != worker:
            totals['other_thread'] += 1
        elif 'clear' in union:
            totals['table_init_or_clear'] += 1
        elif not first <= i < last:
            totals['worker_outside_solve'] += 1
        else:
            totals['normalized'] += 1
            totals['missing_chain'] += not symbol
            child_alloc = ('expand_child_alloc' in union or
                           ('expand_alloc_call' in union and symbol.startswith(('_mi_', 'mi_'))))
            if child_alloc:
                region = 'dfpn'
                union |= {'expand_child_alloc'}
                if 'expand_child_alloc' in leaf or symbol.startswith(('_mi_', 'mi_')):
                    leaf |= {'expand_child_alloc'}
            totals[region if scope or region != 'other' else 'unattributed'] += 1
            if region in ('dfpn', 'verifier'):
                inclusive.update((region, c) for c in CATEGORIES if c in union)
                self_time.update((region, c) for c in CATEGORIES if c in leaf)
            ceilings['evasion_generation'] += region == 'dfpn' and (
                'expand_generate' in union or 'expand' in union and 'move_generation' in union
                and 'core_defense_probe' not in union)
            # This deliberately includes the parts of expand shared with attacker nodes.
            ceilings['batch_capture'] += region == 'dfpn' and 'expand' in union
            ceilings['isolated_capture_probe'] += 'core_defense_probe' in union
            ceilings['attack_recalculation'] += region != 'other' and bool(
                {'reverse_attacks', 'direct'}.intersection(union))
            ceilings['expand_child_alloc'] += child_alloc or 'expand_child_free' in union
            if 'advice_lookup' in union:
                clone = bool({'position_clone', 'advice_clone_call'}.intersection(union))
                update = bool({'position_update', 'advice_make_call'}.intersection(union))
                ceilings['reversible_advice'] += clone
                ceilings['advice_make_or_clone'] += clone or update
    worker_samples = totals['total'] - totals['other_thread']
    if totals['normalized'] < worker_samples * 0.90:
        raise ValueError(f'Mate scope not resolved for {name}: {dict(totals)}')
    return totals, inclusive, self_time, ceilings


def count_fields(line):
    return {key: int(value) for key, value in re.findall(r'(\w+)=(\d+)', line)}


def write_csv(path, header, rows):
    with path.open('w', newline='') as file:
        writer = csv.writer(file, lineterminator='\n')
        writer.writerow(header)
        writer.writerows(rows)


def share(value, divisor):
    return f'{100 * value / divisor:.4f}' if divisor else ''


def profiles(args):
    mix, coverage, targets = [], [], []
    classic = set(args.cases) - {'a', 'b'}
    runs = {}
    for name in args.cases:
        runs[name] = report(args.raw, args.engine.resolve(), args.output, name)
        print(name, dict(runs[name][0]), dict(runs[name][3]), flush=True)
    if len(classic) == 5:
        runs['c_total'] = tuple(sum((runs[name][i] for name in classic), Counter()) for i in range(4))
    coverage_keys = ('total', 'lost', 'threads', 'other_thread', 'table_init_or_clear',
                     'worker_outside_solve', 'normalized', 'dfpn', 'verifier',
                     'other', 'unattributed', 'missing_chain', 'recovered_advice_copies')
    for name, (totals, inclusive, self_time, ceilings) in runs.items():
        den = totals['normalized']
        coverage.append((name, *(totals[key] for key in coverage_keys)))
        targets.append((name, den, totals['unattributed'], totals['lost'],
                        *(ceilings[key] for key in CEILINGS), ceilings['isolated_capture_probe'],
                        ceilings['advice_make_or_clone']))
        for region in ('dfpn', 'verifier'):
            for category in CATEGORIES:
                key = (region, category)
                count = inclusive[key]
                alone = self_time[key]
                mix.append((name, region, category, count, alone, share(count, den), share(alone, den),
                            share(count, totals[region]), share(alone, totals[region])))
    write_csv(args.output / 'perf-mix.csv', ('case', 'region', 'category', 'inclusive_samples',
              'self_samples', 'inclusive_pct_total', 'self_pct_total', 'inclusive_pct_region',
              'self_pct_region'), mix)
    write_csv(args.output / 'perf-coverage.csv', ('case', *coverage_keys), coverage)
    write_csv(args.output / 'target-samples.csv', ('case', 'normalized', 'unattributed', 'lost',
              *CEILINGS, 'isolated_capture_probe', 'advice_make_or_clone'), targets)


def join(args):
    with (args.output / 'target-samples.csv').open(newline='') as file:
        samples = {row.pop('case'): {key: int(value) for key, value in row.items()}
                   for row in csv.DictReader(file)}
    caps, tallies = [], {}
    for name in samples.keys() - {'c_total'}:
        counts_path = args.output / f'{name}.counts.txt'
        tallies[name] = {
            line.split()[1] if line.startswith('phase5-region ') else line.split()[0]:
            Counter(count_fields(line)) for line in counts_path.read_text().splitlines()
        }
    if 'c_total' in samples:
        classic = samples.keys() - {'a', 'b', 'c_total'}
        tallies['c_total'] = {
            key: sum((tallies[name][key] for name in classic), Counter())
            for key in tallies[next(iter(classic))]
        }
    for name, row in samples.items():
        den, lost = row['normalized'], row['lost']
        counts = tallies[name]
        occurrences = {
            'evasion_generation': (counts['dfpn']['checked_nodes'], counts['verifier']['checked_nodes']),
            'batch_capture': (counts['dfpn']['capturable_ongoing'], counts['verifier']['capturable_ongoing']),
            'attack_recalculation': tuple(sum(counts[r][k] for k in ('reverse', 'direct', 'two_royals'))
                                          for r in ('dfpn', 'verifier')),
            'expand_child_alloc': (counts['phase5-dfpn']['first_allocations']
                                   + counts['phase5-dfpn']['reallocations'], 0),
            'reversible_advice': (0, counts['phase5-advice']['clones']),
        }
        for category in CEILINGS:
            count = row[category]
            # Broken stacks can hide both region and operation. The upper share assigns all
            # such samples and all lost samples to the target if the operation occurred.
            upper = count + row['unattributed'] + lost if any(occurrences[category]) else 0
            probe = (counts['phase5-dfpn']['capture_probes'],
                     counts['phase5-dfpn']['capture_probes_positive'],
                     share(row['isolated_capture_probe'], den))
            caps.append((name, category, *occurrences[category], count, share(count, den),
                         share(upper, den + lost), *(probe if category == 'batch_capture' else ('', '', ''))))
    write_csv(args.output / 'candidate-ceilings.csv', ('case', 'candidate', 'dfpn_count',
              'verifier_count', 'target_samples', 'target_pct_total', 'upper_pct_total',
              'actual_core_capture_probes', 'positive_core_capture_probes',
              'isolated_capture_probe_pct_total'), caps)


def main():
    parser = argparse.ArgumentParser()
    commands = parser.add_subparsers(required=True)
    perf = commands.add_parser('profiles')
    perf.add_argument('--engine', type=Path, required=True)
    perf.add_argument('--raw', type=Path, required=True)
    perf.add_argument('--output', type=Path, required=True)
    perf.add_argument('cases', nargs='+')
    perf.set_defaults(run=profiles)
    counts = commands.add_parser('join')
    counts.add_argument('--output', type=Path, required=True)
    counts.set_defaults(run=join)
    args = parser.parse_args()
    args.run(args)


if __name__ == '__main__':
    main()
