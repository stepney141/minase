#!/usr/bin/env python3
"""候補の教師ファイルを、手元の機械（作業機とryzen0）で番号の大きい側から1本ずつ生成して受け入れる。

使い方: python3 local_generation.py <機械> <最後の番号> <借りた機械の最後の番号> <借りた機械での生成のサービス名>
<機械>は workstation か ryzen0 である。systemd-run --userのサービスとして作業機で起動し、出力をログへ追記させる。

2026年11月30日に利用者が、生成と学習の費用の上限を5米ドルとし、借りた機械に加えてryzen0でも生成すると決めた。
上限の内で借りた機械が生成できる本は少ないので、作業機もBotと並行して同時18局で生成する。
借りた機械（scripts/vast/nnue/teacher_generation.py）は番号0から<借りた機械の最後の番号>までを小さい側から生成する。
本スクリプトは、どの実行ディレクトリ data/sparse-teacher-recording/gen1-*/gen-1/teacher/ にもなく、
まだ誰も取っていない番号のうち最大のものを、claims/book-<i> を排他的に作って取り、生成する。
借りた機械での生成のサービスが動いている間は、<借りた機械の最後の番号>以下の番号を取らない。
取った番号の生成が途中で止まった場合は、同じ機械で起動し直すと、その機械が取った番号を先に続ける。
回収済みの塊が借りた機械の実行ディレクトリ remote/work/book-<i>/ にあれば、出力先が空のときに限って送り、続きから生成させる。
生成の条件とシードは借りた機械と同じであり、番号iのシードは 12,100,000,000 + 100,000×i である。
完成した本と生成ログは、借りた機械と同じ common.inspect_teacher の検査に通したものだけを gen1-<機械>/gen-1/ へハードリンクで置く。
検査に通らない場合と、生成器が0以外で終わった場合は、止まって報告する。
"""

from datetime import datetime, timezone
import os
from pathlib import Path
import shlex
import subprocess
import sys
import time

ROOT = Path('/home/stepney141/board-games/minase/data/sparse-teacher-recording')
WORKTREE = Path('/home/stepney141/board-games/minase/data/worktrees/sparse-teacher-recording')
GENERATOR = Path('/home/stepney141/board-games/minase/data/worktrees/sparse-teacher-recording-generation')
sys.path.insert(0, str(WORKTREE / 'scripts/vast/common'))
import common  # noqa: E402

COMMIT = 'a1fe66dc8ac7894337b067d407b2164456854b91'
CHECKSUM = '736227caec4d391a73595b47be877dccb06a570baae18e0ca0030b2c0dba0129'
SEED_BASE = 12_100_000_000
SEED_STEP = 100_000
SETTINGS = {'games': 7500, 'nodes': 20000, 'random_moves': 0, 'max_ply': 4000, 'hash_mb': 16, 'chunk_games': 250,
            'record_one_in': 4, 'cheap_nodes': 4000}
MACHINES = {
    'workstation': {'ssh': None, 'repository': str(GENERATOR),
                    'network': f'/mnt/synology_nas/minase/nnue/nets/{CHECKSUM}.bin',
                    'work': str(ROOT / 'gen1-workstation/work'), 'concurrency': 18},
    'ryzen0': {'ssh': ['ssh', '-o', 'BatchMode=yes', '-o', 'ServerAliveInterval=30', '-o', 'ServerAliveCountMax=6',
                       'ryzen0'],
               'repository': '/var/tmp/minase-str', 'network': f'/var/tmp/{CHECKSUM}.bin',
               'work': '/var/tmp/minase-str-work', 'concurrency': 64},
}


def log(message: str) -> None:
    print(f'{datetime.now(timezone.utc):%Y-%m-%dT%H:%M:%SZ} {message}', flush=True)


def shell(machine: dict, command: str, **kwargs) -> subprocess.CompletedProcess:
    prefix = machine['ssh'] or ['bash', '-c']
    return subprocess.run([*prefix, command], text=True, **kwargs)


def accepted() -> set[int]:
    return {int(path.stem.split('-')[1]) for path in ROOT.glob('gen1-*/gen-1/teacher/book-*.mnsd')}


def claim_owner(number: int) -> str | None:
    path = ROOT / 'claims' / f'book-{number}'
    return path.read_text().strip() if path.is_file() else None


def take(name: str, last: int, rented_last: int, rented_service: str) -> int | None:
    """自分が取って未完成の番号、なければ誰も取っていない最大の番号を取る。"""
    done = accepted()
    mine = [number for number in range(last + 1) if number not in done and claim_owner(number) == name]
    if mine:
        return max(mine)
    rented_active = subprocess.run(['systemctl', '--user', 'is-active', '-q', rented_service]).returncode == 0
    for number in range(last, -1, -1):
        if number in done or (rented_active and number <= rented_last):
            continue
        try:
            descriptor = os.open(ROOT / 'claims' / f'book-{number}', os.O_WRONLY | os.O_CREAT | os.O_EXCL)
        except FileExistsError:
            continue
        with os.fdopen(descriptor, 'w') as stream:
            stream.write(f'{name}\n')
        return number
    return None


def carry_chunks(machine: dict, number: int, directory: str) -> None:
    """出力先が空なら、借りた機械から回収済みの塊を送る。"""
    listing = shell(machine, f'mkdir -p {directory} && ls {directory}', check=True, stdout=subprocess.PIPE).stdout.split()
    if listing:
        return
    source = ROOT / 'gen1-rented/remote/work' / f'book-{number}'
    if not (source / 'config.json').is_file():
        return
    files = [str(source / 'config.json')]
    for chunk in sorted(source.glob('chunk-*.mnsd')):
        if chunk.with_suffix('.json').is_file():
            files.extend([str(chunk), str(chunk.with_suffix('.json'))])
    target = f'ryzen0:{directory}/' if machine['ssh'] else f'{directory}/'
    subprocess.run(['rsync', '-a', *files, target], check=True)
    log(f'本{number}: 借りた機械から{(len(files) - 1) // 2}塊を引き継ぎます')


def generate(name: str, machine: dict, number: int) -> None:
    directory = f'{machine["work"]}/book-{number}'
    carry_chunks(machine, number, directory)
    seed = SEED_BASE + SEED_STEP * number
    command = (f'cd {machine["repository"]} && nice -n 10 target/release/minase data selfplay generate '
               f'--eval-file {shlex.quote(machine["network"])} --output-dir {directory} --seed {seed} '
               f'--games {SETTINGS["games"]} --nodes {SETTINGS["nodes"]} --random-moves {SETTINGS["random_moves"]} '
               f'--concurrency {machine["concurrency"]} --max-ply {SETTINGS["max_ply"]} '
               f'--hash-mb {SETTINGS["hash_mb"]} --chunk-games {SETTINGS["chunk_games"]} '
               f'--record-one-in {SETTINGS["record_one_in"]} --cheap-nodes {SETTINGS["cheap_nodes"]} '
               f'>> {directory}.log 2>&1')
    log(f'本{number}: 生成を始めます')
    while True:
        code = shell(machine, command).returncode
        if code == 0:
            break
        if machine['ssh'] is None or code != 255:
            raise SystemExit(f'本{number}: 生成器が終了コード{code}で終わりました')
        log(f'本{number}: SSHが切れたので、生成器が終わるのを待ってから続きを生成します')
        # 角括弧は、pgrepを起動したシェル自身のコマンドラインに一致させないためのものである。
        while shell(machine, f'pgrep -f -- "[-]-output-dir {directory} " > /dev/null').returncode != 1:
            time.sleep(60)
    run_dir = ROOT / f'gen1-{name}'
    path = run_dir / f'remote/teacher/book-{number}.mnsd'
    log_path = run_dir / f'remote/logs/book-{number}.log'
    prefix = 'ryzen0:' if machine['ssh'] else ''
    subprocess.run(['rsync', '-a', f'{prefix}{directory}/teacher.mnsd', str(path)], check=True)
    subprocess.run(['rsync', '-a', f'{prefix}{directory}.log', str(log_path)], check=True)
    expected = {'generation_commit': COMMIT, 'network_checksum': CHECKSUM, 'rule_set': 'L1,L2,P0,P3,R1,E1,E3',
                'teacher_search_budget': SETTINGS['nodes'], 'seed': seed}

    def inspect(arguments: list[str], **kwargs) -> subprocess.CompletedProcess:
        return common.run_timed(arguments, 600, **kwargs)

    _, entries = common.inspect_teacher(GENERATOR / 'target/release/minase', path, log_path, expected, SETTINGS,
                                        inspect)
    os.link(log_path, run_dir / 'gen-1/logs' / log_path.name)
    os.link(path, run_dir / 'gen-1/teacher' / path.name)
    shell(machine, f'rm -r {directory} {directory}.log', check=True)
    log(f'本{number}: 受け入れました 記録局面数={entries}')


def main(argv: list[str]) -> int:
    name, last, rented_last, rented_service = argv[0], int(argv[1]), int(argv[2]), argv[3]
    machine = MACHINES[name]
    run_dir = ROOT / f'gen1-{name}'
    for directory in (ROOT / 'claims', run_dir / 'remote/teacher', run_dir / 'remote/logs', run_dir / 'gen-1/teacher',
                      run_dir / 'gen-1/logs'):
        directory.mkdir(parents=True, exist_ok=True)
    head = shell(machine, f'git -C {machine["repository"]} rev-parse HEAD', check=True,
                 stdout=subprocess.PIPE).stdout.strip()
    network = shell(machine, f'sha256sum {shlex.quote(machine["network"])}', check=True,
                    stdout=subprocess.PIPE).stdout.split()[0]
    if head != COMMIT or network != CHECKSUM:
        raise SystemExit(f'{name}のコミットまたはネットが一致しません: {head} {network}')
    while True:
        number = take(name, last, rented_last, rented_service)
        if number is None:
            if subprocess.run(['systemctl', '--user', 'is-active', '-q', rented_service]).returncode == 0:
                time.sleep(300)
                continue
            break
        generate(name, machine, number)
    log('完了: 取れる番号がありません')
    return 0


if __name__ == '__main__':
    sys.exit(main(sys.argv[1:]))
