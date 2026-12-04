#!/usr/bin/env python3
"""候補の教師の残りの本を、借りた生成機、ryzen0、および作業機の3か所で並行して生成し、受け入れる。

使い方: python3 generate_all.py <UTCの絶対期限> <費用の上限（米ドル）> <最初の境界> <作業機の同時対局数>
systemd-run --userのサービスとして作業機で起動し、出力をログへ追記させる。

2026年12月4日に利用者が、残りの本を借りた生成機、ryzen0、および作業機のすべてで生成すると決めた。
番号1〜128の本を、境界b以下の番号を借りた生成機が小さい番号から、bより大きい番号をryzen0と作業機が大きい番号から
1本ずつ生成する。番号0は試走で生成済みである。
借りた生成機は、第3世代の generate_auto.py と同じく制御スクリプト scripts/vast/nnue/teacher_generation.py を、
出品が途絶えるたびにオンデマンド、中断可能の順に借り方を替えて起動し直す。実行ディレクトリは
teacher-runs/gen3-b<最初の番号>-<最後の番号>-<借り方>/ であり、起動の前に受け入れ済みの本をその gen-3/ へハードリンクで置いて、
制御スクリプトに受け入れ済みとして飛ばさせる。
借りた生成機が境界までを終えた時点で、ryzen0と作業機がまだ手を付けていない番号が残っていれば、
境界をその最大の番号まで上げて、借りた生成機に続きを生成させる。ryzen0と作業機は境界より大きい番号だけを取る。
ryzen0と作業機は、生成器を出力先の塊から再開できるので、同じ番号をやり直すと続きから進む。
完成した本と生成ログは、借りた機械の場合と同じ common.inspect_teacher の検査に通してから、
data/nnue-teacher-without-adjudication/candidate/{teacher,logs}/ へハードリンクで置く。
費用は最初の起動時の口座の残高からの減少で数え、上限に達したら借りた生成機を止める。
制御スクリプトが出品の不足以外の理由で終わった場合は、借りた生成機を止めて報告し、ryzen0と作業機は続ける。
"""

from datetime import datetime, timezone
import json
import os
from pathlib import Path
import shlex
import subprocess
import sys
import threading
import time

REPOSITORY = Path('/home/stepney141/board-games/minase')
WORKTREE = REPOSITORY / 'data/worktrees/nnue-teacher-without-adjudication'
DATA = REPOSITORY / 'data/nnue-teacher-without-adjudication'
ROOT = DATA / 'teacher-runs'
CANDIDATE = DATA / 'candidate'
sys.path.insert(0, str(WORKTREE / 'scripts/vast/common'))
import common  # noqa: E402

GENERATION = 3
LAST = 128
REFERENCE = 'refs/nnue-teacher-without-adjudication/generation'
NETWORK_SHA256 = '736227caec4d391a73595b47be877dccb06a570baae18e0ca0030b2c0dba0129'
LOCAL_NETWORK = f'/mnt/synology_nas/minase/nnue/nets/{NETWORK_SHA256}.bin'
SEED_BASE = 9_300_000_000
SEED_STEP = 100_000
SETTINGS = {'games': 7500, 'nodes': 20000, 'random_moves': 0, 'max_ply': 4000, 'hash_mb': 16, 'chunk_games': 250}
EXCLUDED_MACHINES = [155327, 146109]
RENTAL_MODES = (('on-demand', '1.5'), ('interruptible', '1.5'))
NO_OFFER = '条件を満たす出品がありません'
RYZEN0 = {'name': 'ryzen0', 'ssh': ['ssh', '-o', 'BatchMode=yes', '-o', 'ServerAliveInterval=30',
                                    '-o', 'ServerAliveCountMax=6', 'ryzen0'],
          'repository': '/var/tmp/minase-ntwa', 'work': '/var/tmp/minase-ntwa-work',
          'network': f'/var/tmp/minase-ntwa-net/{NETWORK_SHA256}.bin', 'concurrency': 64, 'nice': 10}

lock = threading.Lock()
claims: dict[str, int] = {}
boundary = 0


def log(message: str) -> None:
    print(f'{datetime.now(timezone.utc):%Y-%m-%dT%H:%M:%SZ} {message}', flush=True)


def git(*args: str) -> str:
    return subprocess.run(['git', '-C', str(WORKTREE), *args], check=True, text=True,
                          stdout=subprocess.PIPE).stdout.strip()


def accepted() -> set[int]:
    return {int(path.stem.split('-')[1]) for path in (CANDIDATE / 'teacher').glob('book-*.mnsd')}


def link_into_candidate(teacher: Path, log_path: Path) -> None:
    for source, target in ((log_path, CANDIDATE / 'logs' / log_path.name),
                           (teacher, CANDIDATE / 'teacher' / teacher.name)):
        if not target.exists():
            os.link(source, target)


def inspect(teacher: Path, log_path: Path, number: int, commit: str) -> int:
    expected = {'generation_commit': commit, 'network_checksum': NETWORK_SHA256,
                'rule_set': 'L1,L2,P0,P3,R1,E1,E3', 'teacher_search_budget': SETTINGS['nodes'],
                'seed': SEED_BASE + SEED_STEP * number}
    _, entries = common.inspect_teacher(ROOT / 'bin/minase', teacher, log_path, expected, SETTINGS,
                                        lambda arguments, **kwargs: common.run_timed(arguments, 600, **kwargs))
    return entries


def write_state() -> None:
    (ROOT / 'state.json').write_text(json.dumps({'boundary': boundary, 'claims': claims}) + '\n')


def claim(leg: str) -> int | None:
    """境界より大きく、受け入れ済みでも他の場所の生成中でもない最大の番号を取る。"""
    with lock:
        busy = set(claims.values()) | accepted()
        free = [number for number in range(boundary + 1, LAST + 1) if number not in busy]
        if not free:
            claims.pop(leg, None)
            write_state()
            return None
        claims[leg] = free[-1]
        write_state()
        return free[-1]


def generate_command(machine: dict, number: int, output: str) -> str:
    seed = SEED_BASE + SEED_STEP * number
    return (f'cd {machine["repository"]} && nice -n {machine["nice"]} target/release/minase data selfplay generate '
            f'--eval-file {shlex.quote(machine["network"])} --output-dir {output} --seed {seed} '
            f'--games {SETTINGS["games"]} --nodes {SETTINGS["nodes"]} --random-moves {SETTINGS["random_moves"]} '
            f'--concurrency {machine["concurrency"]} --max-ply {SETTINGS["max_ply"]} '
            f'--hash-mb {SETTINGS["hash_mb"]} --chunk-games {SETTINGS["chunk_games"]} >> {output}.log 2>&1')


def top_leg(machine: dict, commit: str) -> None:
    """境界より大きい番号を大きい側から1本ずつ生成して受け入れる。"""
    name = machine['name']
    run_dir = ROOT / name
    for directory in (run_dir / 'teacher', run_dir / 'logs'):
        directory.mkdir(parents=True, exist_ok=True)
    while (number := claim(name)) is not None:
        output = f'{machine["work"]}/book-{number}'
        command = generate_command(machine, number, output)
        log(f'{name}: 本{number}の生成を始めます')
        started = time.monotonic()
        while True:
            if 'ssh' in machine:
                code = subprocess.run([*machine['ssh'], command]).returncode
            else:
                code = subprocess.run(['bash', '-c', command]).returncode
            if code == 0:
                break
            if 'ssh' not in machine or code != 255:
                raise RuntimeError(f'{name}: 本{number}の生成器が終了コード{code}で終わりました')
            log(f'{name}: 本{number}のSSHが切れたので、生成器が終わるのを待って同じ出力先で続けます')
            while subprocess.run([*machine['ssh'], f'pgrep -f -- "[-]-output-dir {output} " > /dev/null']).returncode != 1:
                time.sleep(60)
        teacher = run_dir / f'teacher/book-{number}.mnsd'
        log_path = run_dir / f'logs/book-{number}.log'
        if 'ssh' in machine:
            host = machine['ssh'][-1]
            subprocess.run(['rsync', '-a', f'{host}:{output}/teacher.mnsd', str(teacher)], check=True)
            subprocess.run(['rsync', '-a', f'{host}:{output}.log', str(log_path)], check=True)
        else:
            os.replace(f'{output}/teacher.mnsd', teacher)
            os.replace(f'{output}.log', log_path)
        entries = inspect(teacher, log_path, number, commit)
        with lock:
            link_into_candidate(teacher, log_path)
            claims.pop(name, None)
            write_state()
        if 'ssh' in machine:
            subprocess.run([*machine['ssh'], f'rm -r {output} {output}.log'], check=True)
        else:
            subprocess.run(['rm', '-r', output], check=True)
        log(f'{name}: 本{number}を受け入れました 記録局面数={entries} 経過{time.monotonic() - started:.0f}秒')
    log(f'{name}: 取れる番号がなくなりました')


def credit() -> float:
    return float(json.loads(common.call(600, 'show', 'user', '--raw'))['credit'])


def rented_leg(commit: str, deadline: str, budget: float) -> None:
    """境界以下の未受け入れの番号を、制御スクリプトで小さい側から生成する。境界を上げながら続ける。"""
    global boundary
    baseline = ROOT / 'credit-start'
    if not baseline.is_file():
        baseline.write_text(f'{credit()}\n')
    start_credit = float(baseline.read_text())
    end = datetime.strptime(deadline, '%Y-%m-%dT%H:%M:%SZ').replace(tzinfo=timezone.utc).timestamp()
    mode_index = 0
    while True:
        with lock:
            done = accepted()
            pending = [number for number in range(1, boundary + 1) if number not in done]
            if not pending:
                busy = set(claims.values()) | done
                free = [number for number in range(boundary + 1, LAST + 1) if number not in busy]
                if not free:
                    log('借りた生成機: 生成する番号が残っていません')
                    return
                boundary = free[-1]
                write_state()
                log(f'借りた生成機: 境界を{boundary}へ上げます')
                pending = [number for number in range(1, boundary + 1) if number not in done]
            first, last = pending[0], boundary
        spent = start_credit - credit()
        if spent >= budget:
            log(f'借りた生成機: 費用が上限に達したので止めます（{spent:.2f}米ドル）')
            return
        if end - time.time() < 1800:
            log('借りた生成機: 絶対期限まで30分を切ったので止めます')
            return
        mode, price = RENTAL_MODES[mode_index]
        run_dir = ROOT / f'gen{GENERATION}-b{first}-{last}-{mode}'
        teacher_dir = run_dir / f'gen-{GENERATION}/teacher'
        logs_dir = run_dir / f'gen-{GENERATION}/logs'
        teacher_dir.mkdir(parents=True, exist_ok=True)
        logs_dir.mkdir(parents=True, exist_ok=True)
        for number in range(first, last + 1):
            source = CANDIDATE / f'teacher/book-{number}.mnsd'
            if source.is_file() and not (teacher_dir / source.name).exists():
                os.link(CANDIDATE / f'logs/book-{number}.log', logs_dir / f'book-{number}.log')
                os.link(source, teacher_dir / source.name)
        state_path = run_dir / 'state.json'
        state = json.loads(state_path.read_text()) if state_path.is_file() else {
            'rental_count': 0, 'rentals': [], 'excluded_machine_ids': [], 'current': None}
        state['excluded_machine_ids'] = sorted(set(state['excluded_machine_ids']) | set(EXCLUDED_MACHINES))
        state_path.write_text(json.dumps(state) + '\n')
        events = run_dir / 'events.jsonl'
        before = len(events.read_text().splitlines()) if events.is_file() else 0
        command = ['python3', 'scripts/vast/nnue/teacher_generation.py', 'run', '--run-dir', str(run_dir),
                   '--repo', str(WORKTREE), '--ref', REFERENCE, '--commit', commit,
                   '--minase-bin', str(ROOT / 'bin/minase'), '--eval-file', LOCAL_NETWORK,
                   '--generation', str(GENERATION), '--first-book', str(first), '--last-book', str(last),
                   '--seed-base', str(SEED_BASE), '--seed-book-step', str(SEED_STEP),
                   '--games', '7500', '--nodes', '20000', '--random-moves', '0', '--max-ply', '4000',
                   '--hash-mb', '16', '--chunk-games', '250', '--rental', mode, '--max-price', price,
                   '--deadline', deadline, '--max-cost', str(budget), '--max-rentals', '1000']
        log(f'借りた生成機: {run_dir.name}を起動します')
        with (ROOT / f'{run_dir.name}.log').open('a') as output:
            code = subprocess.run(command, cwd=WORKTREE, stdout=output, stderr=subprocess.STDOUT).returncode
        rows = [json.loads(line) for line in events.read_text().splitlines()[before:]] if events.is_file() else []
        progressed = any(row['event'] in ('generation_resumed', 'accepted') for row in rows)
        reasons = [row['reason'] for row in rows if row['event'] == 'finished']
        reason = reasons[-1] if reasons else '終了の記録がありません'
        with lock:
            for book in teacher_dir.glob('book-*.mnsd'):
                link_into_candidate(book, logs_dir / f'{book.stem}.log')
        log(f'借りた生成機: {run_dir.name}が終わりました 終了コード={code} 生成の進行={progressed} 理由={reason}')
        if code == 0:
            mode_index = 0
            continue
        if reason != NO_OFFER:
            log(f'借りた生成機: 出品の不足以外の理由で終わったので止めます（{reason}）')
            return
        if progressed:
            mode_index = 0
            continue
        mode_index += 1
        if mode_index == len(RENTAL_MODES):
            mode_index = 0
            log('借りた生成機: どちらの借り方でも借りられないので10分待ちます')
            time.sleep(600)


def main(argv: list[str]) -> int:
    global boundary
    deadline, budget, first_boundary, local_concurrency = argv[0], float(argv[1]), int(argv[2]), int(argv[3])
    commit = git('rev-parse', '--verify', REFERENCE + '^{commit}')
    for directory in (ROOT / 'bin', CANDIDATE / 'teacher', CANDIDATE / 'logs'):
        directory.mkdir(parents=True, exist_ok=True)
    if not (ROOT / 'bin/minase').is_file():
        raise SystemExit('受け入れの検査に使う生成用のコミットの実行ファイル teacher-runs/bin/minase がありません')
    state = ROOT / 'state.json'
    boundary = json.loads(state.read_text())['boundary'] if state.is_file() else first_boundary
    remote_head = subprocess.run([*RYZEN0['ssh'], f'git -C {RYZEN0["repository"]} rev-parse HEAD'], check=True,
                                 text=True, stdout=subprocess.PIPE).stdout.strip()
    remote_sum = subprocess.run([*RYZEN0['ssh'], f'sha256sum {RYZEN0["network"]}'], check=True, text=True,
                                stdout=subprocess.PIPE).stdout.split()[0]
    if remote_head != commit or remote_sum != NETWORK_SHA256:
        raise SystemExit(f'ryzen0のコミットまたはネットが一致しません: {remote_head} {remote_sum}')
    local = {'name': 'local', 'repository': str(DATA / 'generation'), 'work': str(ROOT / 'local/work'),
             'network': LOCAL_NETWORK, 'concurrency': local_concurrency, 'nice': 10}
    Path(local['work']).mkdir(parents=True, exist_ok=True)
    log(f'開始: 境界={boundary} 費用の上限={budget} 絶対期限={deadline} 受け入れ済み={len(accepted())}本')
    threads = [threading.Thread(target=top_leg, args=(machine, commit), name=machine['name'])
               for machine in (RYZEN0, local)]
    for thread in threads:
        thread.start()
    rented_leg(commit, deadline, budget)
    for thread in threads:
        thread.join()
    missing = [number for number in range(LAST + 1) if number not in accepted()]
    if missing:
        log(f'未完了: 受け入れていない番号 {missing}')
        return 1
    log('完了: 番号0〜128の本がすべてそろいました')
    return 0


if __name__ == '__main__':
    sys.exit(main(sys.argv[1:]))
