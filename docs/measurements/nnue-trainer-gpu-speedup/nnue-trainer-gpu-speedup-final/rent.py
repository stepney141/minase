#!/usr/bin/env python3
"""フェーズ5の借りた機械での測定を、借りる、送る、測る、受け取る、削除するの順に行う。

使い方: rent.py <出品ID> <作業ディレクトリ>
作業ディレクトリに instance-id、ssh-address、および受け取った out/ を置く。
作成時に3時間後の自己停止を予約する。受け取りに失敗した機械は削除せずに残し、異常で終わる。
"""
import json
import math
from pathlib import Path
import subprocess
import sys
import time

ROOT = Path('/home/stepney141/board-games/minase')
sys.path.insert(0, str(ROOT / 'scripts/vast/common'))
import common  # noqa: E402

REMOTE = '/workspace/job'
IMAGE = 'rust:1.98.0-bookworm'
SELF_STOP_HOURS = 3
WAIT_HOURS = 2.5


def main() -> int:
    offer, work = sys.argv[1], Path(sys.argv[2]).resolve()
    work.mkdir(parents=True, exist_ok=True)
    here = Path(__file__).resolve().parent
    worktree = ROOT / 'data/worktrees/nnue-trainer-gpu-speedup'
    bundle = work / 'src.bundle'
    subprocess.run(['git', '-C', str(worktree), 'bundle', 'create', str(bundle), 'nnue-trainer-gpu-speedup'],
                   check=True)
    deadline = math.ceil(time.time() + SELF_STOP_HOURS * 3600)
    (work / 'onstart.sh').write_text(common.onstart_prefix(deadline))
    print('credit before', json.loads(common.call(600, 'show', 'user', '--raw'))['credit'], flush=True)
    instance_id = common.create(offer, 'minase-nnue-trainer-gpu-speedup', work / 'onstart.sh', IMAGE, 60)
    (work / 'instance-id').write_text(f'{instance_id}\n')
    print('instance', instance_id, flush=True)
    common.wait_running(instance_id, 900)
    host, port = common.ssh_address(instance_id, 600)
    (work / 'ssh-address').write_text(f'{host} {port}\n')
    common.wait_ssh(instance_id, host, port)
    state = common.instance(instance_id, 600)
    (work / 'instance.json').write_text(json.dumps(state, ensure_ascii=False) + '\n')
    common.ssh(host, port, f'mkdir -p {REMOTE}/teacher', timeout=120)
    started = time.monotonic()
    common.scp(host, port, REMOTE + '/', bundle, here / 'remote.sh')
    teacher = ROOT / 'data/nnue-generation-iteration/gen-1/teacher'
    common.scp(host, port, REMOTE + '/teacher/', *sorted(teacher.glob('book-*.mnsd')))
    print(f'upload seconds {time.monotonic() - started:.1f}', flush=True)
    common.ssh(host, port, f'cd {REMOTE} && (setsid nohup bash remote.sh > /dev/null 2>&1 < /dev/null &)',
               timeout=120)
    end = time.monotonic() + WAIT_HOURS * 3600
    while time.monotonic() < end:
        time.sleep(60)
        try:
            common.ssh(host, port, f'test -f {REMOTE}/done', timeout=60)
            break
        except subprocess.SubprocessError:
            continue
    else:
        print('remote job did not finish before the wait limit', flush=True)
    common.rsync_to(host, port, f'{REMOTE}/out', work)
    common.rsync_to(host, port, f'{REMOTE}/remote.log', work)
    if not (work / 'out').is_dir() or not (work / 'remote.log').is_file():
        print('fetch incomplete; leaving the instance for manual salvage', flush=True)
        return 1
    common.destroy(instance_id)
    print('destroyed', instance_id, flush=True)
    return 0


if __name__ == '__main__':
    sys.exit(main())
