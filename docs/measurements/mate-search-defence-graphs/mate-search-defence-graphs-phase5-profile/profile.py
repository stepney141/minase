#!/usr/bin/env python3
import argparse
import csv
import hashlib
import json
import os
from pathlib import Path
import re
import subprocess
import tempfile

PERIOD = 8_000_009


def cases(inputs, problems):
    matenro = json.loads((inputs / 'matenro.json').read_text())['sfen']
    yield 'a', matenro, 'any', 256, 'infinite'
    yield 'b', matenro, 'shortest', 1024, 'infinite nodes 50000000'
    source = json.loads((inputs / 'final-cond-m.json').read_text())['records']
    top = sorted(source, key=lambda row: (-row['stats']['visits'], row['id']))[:5]
    with problems.open(newline='') as file:
        positions = {row['id']: row['sfen'] for row in csv.DictReader(file)}
    for row in top:
        name = row['id']
        if row['error'] is not None or row['rules'] != 'JCSA' or row['hash_mib'] != 1024:
            raise ValueError(f'Unexpected final-cond-m conditions for {name}')
        yield name, positions[name], 'shortest_and_cooks', 1024, 'infinite nodes 60000000'


def run(command, stderr, eval_file, sfen, goal, hash_mib, budget):
    with subprocess.Popen(command, stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                          stderr=stderr, text=True) as proc:
        try:
            def send(*lines):
                proc.stdin.write('\n'.join(lines) + '\n')
                proc.stdin.flush()

            def receive(prefix):
                for line in proc.stdout:
                    line = line.strip()
                    if line.startswith(('info string error:', 'error')):
                        raise RuntimeError('USI error; inspect USI interaction privately')
                    yield line
                    if line == prefix or line.startswith(prefix + ' '):
                        return
                raise RuntimeError(f'USI ended before {prefix}')

            send('usi')
            for _ in receive('usiok'):
                pass
            send('setoption name RuleSet value JCSA', 'setoption name Threads value 1',
                 'setoption name USI_Hash value 1', f'setoption name EvalFile value {eval_file}',
                 f'setoption name MateGoal value {goal}', 'isready')
            for _ in receive('readyok'):
                pass
            send(f'setoption name USI_Hash value {hash_mib}', 'usinewgame',
                 f'position sfen {sfen}', f'go mate {budget}')
            stats = None
            shortest = None
            cook = None
            for line in receive('checkmate'):
                if line.startswith('info string mate-stats '):
                    stats = dict(word.split('=', 1) for word in line.split()[3:])
                if line.startswith('info string mate-shortest '):
                    shortest = dict(word.split('=', 1) for word in line.split()[3:])
                if line.startswith('info string mate-cook '):
                    words = line.split(' moves', 1)[0].split()[3:]
                    allowed = {'status', 'limit', 'final_move', 'ply', 'plies', 'plies_status', 'line', 'reason'}
                    cook = {key: val for key, val in (word.split('=', 1) for word in words)
                            if key in allowed}
                if line == 'checkmate' or line.startswith('checkmate '):
                    result = line.split()[1:]
                    terminal = result[0] if result in (['nomate'], ['timeout'], ['notimplemented']) else 'mate'
                    moves = len(result) if terminal == 'mate' else 0
                    digest = hashlib.sha256(line.encode()).hexdigest()
            send('quit')
            if proc.wait(timeout=60) != 0 or stats is None or 'visits' not in stats:
                raise RuntimeError('Failed USI run')
            return {key: value for key, value in stats.items() if not key.endswith('_us')} | {
                'checkmate': terminal, 'moves': moves, 'checkmate_sha256': digest,
                'shortest': shortest, 'cook': cook,
            }
        finally:
            if proc.poll() is None:
                proc.kill()


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument('mode', choices=('base', 'perf', 'counts'))
    parser.add_argument('--engine', type=Path, required=True)
    parser.add_argument('--inputs', type=Path, required=True)
    parser.add_argument('--problems', type=Path, required=True)
    parser.add_argument('--eval-file', type=Path, required=True)
    parser.add_argument('--raw', type=Path, required=True)
    parser.add_argument('--output', type=Path, required=True)
    parser.add_argument('--cases', nargs='+')
    parser.add_argument('--call-graph', default='fp')
    args = parser.parse_args()
    affinity = os.sched_getaffinity(0)
    if len(affinity) != 1 or not affinity <= {6, 7}:
        parser.error('Use taskset to select CPU 6 or 7')
    params = dict((name, (sfen, goal, size, budget)) for name, sfen, goal, size, budget
                  in cases(args.inputs, args.problems))
    args.raw.mkdir(parents=True, exist_ok=True)
    args.output.mkdir(parents=True, exist_ok=True)
    for name in args.cases or params:
        sfen, goal, size, budget = params[name]
        cmd = [str(args.engine.resolve()), '--protocol', 'usi']
        data = args.raw / f'{name}.perf.data'
        if args.mode == 'perf':
            cmd = ['perf', 'record', '-o', str(data), '-m', '128',
                   '-e', f'cpu_core/cycles,period={PERIOD}/u',
                   '--call-graph', args.call_graph, '--user-callchains', '--', *cmd]
        with tempfile.TemporaryFile(mode='w+') as stderr:
            try:
                stats = run(cmd, stderr, args.eval_file, sfen, goal, size, budget)
            except RuntimeError:
                stderr.seek(0)
                # Do not copy engine diagnostics, which may contain the input position.
                for line in stderr:
                    if line.startswith(('[ perf record:', 'Error:', 'WARNING:', 'Permission error')):
                        print(line.rstrip())
                raise
            stderr.seek(0)
            text = stderr.read()
        if args.mode == 'perf':
            (args.output / f'{name}.record.txt').write_text(''.join(
                line for line in text.splitlines(keepends=True)
                if line.startswith(('[ perf record:', 'WARNING:'))))
            with (args.output / f'{name}.evlist.txt').open('wb') as file:
                subprocess.run(['perf', 'evlist', '-v', '-i', str(data)], stdout=file, check=True)
            event = (args.output / f'{name}.evlist.txt').read_text()
            if not re.search(rf'(?m)^cpu_core/.*\{{ sample_period, sample_freq \}}: {PERIOD}\b', event):
                raise ValueError(f'Unexpected sampling period for {name}: {event!r}')
        if args.mode == 'counts':
            counts = [line for line in text.splitlines() if line.startswith('phase5-')]
            if not counts:
                raise RuntimeError(f'Missing diagnostic counters for {name}')
            (args.output / f'{name}.counts.txt').write_text('\n'.join(counts) + '\n')
        (args.output / f'{name}.{args.mode}.json').write_text(json.dumps(stats, indent=2) + '\n')
        print(name, args.mode, stats, flush=True)


if __name__ == '__main__':
    main()
