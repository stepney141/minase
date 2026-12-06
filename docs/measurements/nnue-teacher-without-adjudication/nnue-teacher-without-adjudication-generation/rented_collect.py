#!/usr/bin/env python3
"""vast.aiの認証が切れて制御スクリプトが終了した後に、借りたままの生成機から候補の教師の本を回収して受け入れる。

使い方: python3 rented_collect.py <実行ディレクトリの名前> <最後の番号> <UTCの停止時刻>
systemd-run --userのサービスとして作業機で起動し、出力をログへ追記させる。

世代反復の第3世代の付随ディレクトリの rented_collect.py と同じ手順を、本書の実行ディレクトリに合わせたものである。
2026年12月4日16時22分（UTC）に2段階認証のセッションが切れ、制御スクリプト scripts/vast/nnue/teacher_generation.py が、
生成機を削除できないまま終了した。生成機の作業プロセスは制御スクリプトがなくても生成を続けるので、
本スクリプトが、認証の要らないSSHだけで次を行う。

- 60秒おきに、生成機の teacher/gen-3/、logs/gen-3/、および work/gen-3/ を、実行ディレクトリの remote/ の下へ回収する。
- そろった本と生成ログを、制御スクリプトと同じ common.inspect_teacher の検査にかけ、通ったものを実行ディレクトリの
  gen-3/{teacher,logs}/ と data/nnue-teacher-without-adjudication/candidate/{teacher,logs}/ へハードリンクで置く。
- 番号1から<最後の番号>までがすべて候補の教師にそろうか、停止時刻になったら、最後の回収の後に、
  生成機の generation_worker.py stop で生成機を停止する。この停止はコンテナ専用の鍵を使うので、口座の認証を要らない。

生成機の削除は口座の認証を要るので、本スクリプトは行わない。認証を更新した後に削除する。
"""

from datetime import datetime, timezone
import json
import os
from pathlib import Path
import subprocess
import sys
import time

DATA = Path('/home/stepney141/board-games/minase/data/nnue-teacher-without-adjudication')
ROOT = DATA / 'teacher-runs'
CANDIDATE = DATA / 'candidate'
WORKTREE = Path('/home/stepney141/board-games/minase/data/worktrees/nnue-teacher-without-adjudication')
sys.path.insert(0, str(WORKTREE / 'scripts/vast/common'))
import common  # noqa: E402

REMOTE = '/workspace/job'
GENERATION = 3
REFERENCE = 'refs/nnue-teacher-without-adjudication/generation'
NETWORK_SHA256 = '736227caec4d391a73595b47be877dccb06a570baae18e0ca0030b2c0dba0129'
SEED_BASE = 9_300_000_000
SEED_STEP = 100_000
SETTINGS = {'games': 7500, 'nodes': 20000, 'random_moves': 0, 'max_ply': 4000, 'hash_mb': 16, 'chunk_games': 250}


def log(message: str) -> None:
    print(f'{datetime.now(timezone.utc):%Y-%m-%dT%H:%M:%SZ} {message}', flush=True)


def accepted() -> set[int]:
    return {int(path.stem.split('-')[1]) for path in (CANDIDATE / 'teacher').glob('book-*.mnsd')}


def collect(host: str, port: int, run_dir: Path) -> bool:
    """生成機の3つのディレクトリを回収し、すべて成功したかを返す。"""
    shell = 'ssh ' + ' '.join(common.ssh_options(port, '-p'))
    success = True
    for name in ('work', 'teacher', 'logs'):
        destination = run_dir / 'remote' / name
        destination.mkdir(parents=True, exist_ok=True)
        command = ['rsync', '-a', '--timeout=120', '-e', shell, '--exclude', '*.tmp',
                   '--exclude', '.selfplay_generate.lock', '--exclude', 'teacher.mnsd',
                   f'root@{host}:{REMOTE}/{name}/gen-{GENERATION}/', str(destination) + '/']
        code = subprocess.run(command, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL).returncode
        if code not in (0, 24):
            success = False
    return success


def accept(last: int, run_dir: Path, commit: str) -> None:
    done = accepted()
    for number in range(1, last + 1):
        path = run_dir / f'remote/teacher/book-{number}.mnsd'
        log_path = run_dir / f'remote/logs/book-{number}.log'
        if number in done or not path.is_file() or not log_path.is_file():
            continue
        expected = {'generation_commit': commit, 'network_checksum': NETWORK_SHA256,
                    'rule_set': 'L1,L2,P0,P3,R1,E1,E3', 'teacher_search_budget': SETTINGS['nodes'],
                    'seed': SEED_BASE + SEED_STEP * number}
        _, entries = common.inspect_teacher(ROOT / 'bin/minase', path, log_path, expected, SETTINGS,
                                            lambda arguments, **kwargs: common.run_timed(arguments, 600, **kwargs))
        for source, directory in ((log_path, 'logs'), (path, 'teacher')):
            for target in (run_dir / f'gen-{GENERATION}/{directory}' / source.name, CANDIDATE / directory / source.name):
                if not target.exists():
                    os.link(source, target)
        log(f'本{number}: 受け入れました 記録局面数={entries}')


def main(argv: list[str]) -> int:
    name, last, stop_at = argv[0], int(argv[1]), argv[2]
    end = datetime.strptime(stop_at, '%Y-%m-%dT%H:%M:%SZ').replace(tzinfo=timezone.utc).timestamp()
    run_dir = ROOT / name
    commit = subprocess.run(['git', '-C', str(WORKTREE), 'rev-parse', '--verify', REFERENCE + '^{commit}'],
                            check=True, text=True, stdout=subprocess.PIPE).stdout.strip()
    rental = json.loads((run_dir / 'state.json').read_text())['rentals'][-1]
    host, port = rental['address']
    log(f'開始: 生成機 {rental["instance_id"]} {host}:{port} 停止時刻={stop_at}')
    failed_since = None
    while True:
        collected = collect(host, port, run_dir)
        accept(last, run_dir, commit)
        if collected:
            failed_since = None
        else:
            failed_since = failed_since or time.time()
            if time.time() - failed_since >= 1800:
                log('停止: 回収の失敗が30分続きました。生成機の状態を確認してください')
                return 1
        remaining = [number for number in range(1, last + 1) if number not in accepted()]
        reason = None
        if not remaining:
            reason = f'番号1〜{last}がそろいました'
        elif time.time() >= end:
            reason = '停止時刻になりました'
        if reason is not None and collected:
            log(f'生成機を停止します: {reason}')
            command = ['ssh', *common.ssh_options(port, '-p'), f'root@{host}',
                       f'python3 {REMOTE}/generation_worker.py stop']
            code = subprocess.run(command).returncode
            log(f'停止の要求の終了コード={code}。生成機の削除は、認証を更新した後に行ってください')
            return 0 if code == 0 else 1
        time.sleep(60)


if __name__ == '__main__':
    sys.exit(main(sys.argv[1:]))
