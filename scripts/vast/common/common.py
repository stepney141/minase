#!/usr/bin/env python3
"""vast.aiの作成、照会、転送、停止と削除を行う。

使い方: scripts/vast/commonをsys.pathへ追加し、import commonで読み込む。
"""

import argparse
from collections.abc import Iterator
from contextlib import contextmanager
import fcntl
import hashlib
import ipaddress
import json
import math
import os
from pathlib import Path
import re
import shlex
import signal
import stat
import subprocess
import sys
import time
from typing import Any

POLL_SECONDS = 5
OPERATION_SECONDS = 600
SSH_SECONDS = 300

# 第3世代の教師送信で実測した作業機の上り（毎秒約0.78 MB）を下回る速さで見積もる。
TEACHER_UPLOAD_MIN_BYTES_PER_SECOND = 500_000
# SSH接続とファイル一覧のやり取りに、サイズによらない余裕を置く。
TRANSFER_MARGIN_SECONDS = 120
# 転送が時間切れになっても借りた機械を削除できるように残す。
REMOVAL_RESERVE_SECONDS = 600

SPARSE_SEARCH_FIELDS = ('record_one_in', 'cheap_nodes')


class VastError(RuntimeError):
    """操作または状態の確認に失敗したことを表す。"""


class AuthenticationExpired(VastError):
    """口座の認証が失効し、操作を継続できない。"""


class RateLimitExceeded(VastError):
    """429が5回続き、操作を継続できない。"""


class InvalidResponse(VastError):
    """JSONの応答を読めず、操作の結果が確定していない。"""


@contextmanager
def session_lock(path: Path) -> Iterator[None]:
    """同じセッションの起動と取得が重ならないようにする。"""
    with path.open('w') as lock:
        try:
            fcntl.flock(lock, fcntl.LOCK_EX | fcntl.LOCK_NB)
        except BlockingIOError as error:
            raise VastError('同じセッションの起動または取得が実行中です') from error
        yield



def run_timed(args: list[str], seconds: float, *, text: bool = True,
              **kwargs: Any) -> subprocess.CompletedProcess:
    """上限でプロセス群を終了し、5秒で終わらなければ強制終了する。"""
    with subprocess.Popen(args, text=text, start_new_session=True, **kwargs) as process:
        try:
            output, errors = process.communicate(timeout=seconds)
        except BaseException:
            try:
                os.killpg(process.pid, signal.SIGTERM)
            except ProcessLookupError:
                pass
            try:
                process.communicate(timeout=5)
            except subprocess.TimeoutExpired:
                try:
                    os.killpg(process.pid, signal.SIGKILL)
                except ProcessLookupError:
                    pass
                process.communicate()
            raise
        result = subprocess.CompletedProcess(args, process.returncode, output, errors)
        result.check_returncode()
        return result


def call(seconds: float, *args: str, **kwargs: Any) -> str:
    """両出力の401と429を検出し、JSONを要求した操作では応答も検査する。

    429は60秒おきに最大5回試す。停止・削除・copyの通常のテキスト出力は維持する。
    """
    if isinstance(seconds, bool) or not math.isfinite(seconds) or seconds <= 0:
        raise VastError(f'vastaiの上限秒数には正の整数が必要です: {seconds}')
    merge_errors = kwargs.pop('stderr', None) == subprocess.STDOUT
    for attempt in range(5):
        failure = None
        try:
            result = run_timed(['vastai', *map(str, args)], seconds,
                               stdout=subprocess.PIPE, stderr=subprocess.PIPE, **kwargs)
            output, errors = result.stdout, result.stderr
        except subprocess.CalledProcessError as error:
            output, errors, failure = error.stdout, error.stderr, error
        if errors is not None:
            print(errors, end='', file=sys.stderr)
        response = '\n'.join(value for value in (output, errors) if value is not None)
        codes = re.findall(r'"status_code"\s*:\s*"?(401|429)\b', response)
        codes.extend(re.findall(r'Failed with error (401|429):', response))
        if '401' in codes:
            raise AuthenticationExpired('vast.aiの認証が失効しました（状態コード401）')
        if '429' in codes:
            if attempt == 4:
                raise RateLimitExceeded('vast.aiの照会頻度の上限（429）が5回続きました')
            time.sleep(60)
            continue
        if failure is not None:
            raise failure
        if '--raw' in args:
            try:
                json.loads(output)
            except (TypeError, ValueError) as error:
                raise InvalidResponse('vast.aiの応答をJSONとして読めません') from error
        return response if merge_errors else output


def _instances(seconds: float) -> list[dict[str, Any]]:
    """インスタンス一覧を取得し、全要素の形式を検査する。"""
    response = json.loads(call(seconds, 'show', 'instances', '--raw'))
    if not isinstance(response, list) or any(
            not isinstance(i, dict) or i.get('id') is None for i in response):
        raise InvalidResponse('インスタンス一覧の形式が不正です')
    return response


def ids(label: str) -> list[int]:
    """指定ラベルを持つインスタンスのIDを返す。"""
    return [int(i['id']) for i in _instances(600) if i['label'] == label]


def instance(instance_id: int, seconds: float) -> dict[str, Any] | None:
    """指定IDを照会し、削除済みならNoneを返す。"""
    matches = [i for i in _instances(seconds) if str(i['id']) == str(instance_id)]
    if len(matches) > 1:
        raise VastError('同じIDのインスタンスが複数あります')
    return matches[0] if matches else None


def create(offer: str, label: str, onstart: Path, image: str, disk: int,
           *, bid_price: float | None = None) -> int:
    """出品からインスタンスを作り、応答のIDを検査する。"""
    bid = [] if bid_price is None else ['--bid_price', str(bid_price)]
    response = json.loads(call(600, 'create', 'instance', offer, '--image', image,
                            '--disk', str(disk), '--ssh', '--direct', '--cancel-unavail',
                            '--label', label, '--onstart', str(onstart), *bid, '--raw'))
    if not isinstance(response, dict) or 'new_contract' not in response:
        raise InvalidResponse('作成応答にnew_contractがありません')
    value = response['new_contract']
    if type(value) is not int or value <= 0:
        raise InvalidResponse('作成応答に正しいnew_contractがありません')
    return value


def file_sha256(path: Path) -> str:
    """ファイル全体を分割して読み、SHA-256を16進数で返す。

    tatara形式のネットもヘッダと重みを含む全バイトで識別し、構造には依存しない。
    """
    digest = hashlib.sha256()
    with path.open('rb') as stream:
        for block in iter(lambda: stream.read(1024 * 1024), b''):
            digest.update(block)
    return digest.hexdigest()


def transfer_seconds(byte_count: int, remaining_seconds: float, *,
                     min_bytes_per_second: int = 1_000_000) -> float:
    """最低の転送速度と固定の余裕から上限を求め、機械の削除時間を残す。"""
    if type(byte_count) is not int or byte_count < 0 or not math.isfinite(remaining_seconds):
        raise VastError('転送量または期限までの残り秒数が不正です')
    seconds = min(byte_count / min_bytes_per_second + TRANSFER_MARGIN_SECONDS,
                  remaining_seconds - REMOVAL_RESERVE_SECONDS)
    if seconds <= 0:
        raise VastError(f'削除用の{REMOVAL_RESERVE_SECONDS}秒を残すため、転送を開始できません')
    return seconds


def add_sparse_search_arguments(parser: argparse.ArgumentParser) -> None:
    """教師生成の2つの引数を加える。省略した欄は引数の記録に残さない。"""
    parser.add_argument('--record-one-in', type=int, default=argparse.SUPPRESS,
                        help='本探索で値を記録する手の割合1/kの分母k。2以上。--cheap-nodesと併用')
    parser.add_argument('--cheap-nodes', type=int, default=argparse.SUPPRESS,
                        help='値を記録しない手の探索のノード数。1以上--nodes未満。--record-one-inと併用')


def sparse_search_settings(settings: dict[str, Any]) -> dict[str, int]:
    """間引き条件を検査し、生成ジョブに書く欄だけを返す。"""
    fields = {key: settings[key] for key in SPARSE_SEARCH_FIELDS if key in settings}
    if not fields:
        return fields
    if len(fields) != 2:
        raise VastError('--record-one-inと--cheap-nodesは両方指定するか両方省略してください')
    if not 2 <= fields['record_one_in'] < 2**64:
        raise VastError('--record-one-inは2以上2^64未満にしてください')
    if not 1 <= fields['cheap_nodes'] < min(settings['nodes'], 2**32):
        raise VastError('--cheap-nodesは1以上、--nodesと2^32のいずれよりも小さくしてください')
    return fields


def output_fields(output: str) -> dict[str, str]:
    """生成ログとinspectの同名の欄には、最後の値を使う。"""
    fields = {}
    for line in output.splitlines():
        key, separator, value = line.partition(':')
        if separator:
            fields[key.strip()] = value.strip()
    return fields


def read_teacher_summary(log_path: Path, settings: dict[str, Any]) -> dict[str, str]:
    """最後の完了要約を読み、間引きの引数は欄の有無も含めて照合する。"""
    summary = re.split(r'^summary:[ \t]*$', log_path.read_text(), flags=re.MULTILINE)[-1]
    fields = output_fields(summary)
    for key in SPARSE_SEARCH_FIELDS:
        expected = str(settings[key]) if key in settings else None
        if fields.get(key) != expected:
            raise VastError(f'{log_path.name}: 生成ログの{key}が一致しません')
    return fields


def inspect_priority() -> None:
    """教師の検査をnice 19で実行する。"""
    os.nice(19)


def inspect_teacher(binary: Path, path: Path, log_path: Path, expected: dict[str, Any],
                    settings: dict[str, Any], run: Any) -> tuple[int, int]:
    """全対局を復号し、生成条件と局数・局面数を照合して保存局数と記録局面数を返す。"""
    output = run([str(binary), 'data', 'selfplay', 'inspect', str(path)],
                 text=True, stdout=subprocess.PIPE, preexec_fn=inspect_priority).stdout
    header = output_fields(output)
    for key, value in expected.items():
        if str(header[key]) != str(value):
            raise VastError(f'{path.name}: {key}が一致しません')
    log = read_teacher_summary(log_path, settings)
    for key, value in (('games_completed', settings['games']), ('nodes', settings['nodes']),
                       ('max_ply', settings['max_ply']), ('hash_mb', settings['hash_mb']),
                       ('random_moves_max', settings['random_moves'])):
        if int(log[key]) != value:
            raise VastError(f'{path.name}: 生成ログの{key}が一致しません')
    games, discarded = int(header['game_count']), int(log['games_discarded_max_ply'])
    entries = int(header['eligible_positions'])
    if games < 0 or discarded < 0 or games + discarded != settings['games'] or entries < 0:
        raise VastError(f'{path.name}: 局数または局面数が不正です')
    if int(log['recorded_positions']) != entries:
        raise VastError(f'{path.name}: 生成ログの局面数が本の内容と一致しません')
    return games, entries


def change_state(instance_id: int, action: str) -> None:
    """停止または削除を要求し、10分以内に状態を確認する。

    停止では停止状態または一覧からの消失を、削除では一覧からの消失を確認する。
    """
    word = {'stop': '停止', 'destroy': '削除'}[action]
    end = time.monotonic() + OPERATION_SECONDS
    args = [action, 'instance', str(instance_id)]
    if action == 'destroy':
        args.append('-y')
    try:
        print(call(OPERATION_SECONDS, *args), end='', file=sys.stderr)
    except (OSError, subprocess.SubprocessError) as error:
        raise VastError(f'インスタンス {instance_id}: {word}要求が失敗し、{word}を確認できません') from error
    while (remaining := end - time.monotonic()) > 0:
        try:
            state = instance(instance_id, remaining)
            confirmed = (state is None or
                         (action == 'stop' and state['intended_status'] == 'stopped'
                          and state['actual_status'] in ('stopped', 'exited')))
        except (OSError, ValueError, KeyError, TypeError, VastError, subprocess.SubprocessError) as error:
            raise VastError(f'インスタンス {instance_id}: {word}の状態照会に失敗しました') from error
        if confirmed:
            return
        time.sleep(min(POLL_SECONDS, max(0, end - time.monotonic())))
    raise VastError(f'インスタンス {instance_id}: 10分以内に{word}を確認できません')


def stop(instance_id: int) -> None:
    """停止を要求し、停止状態または一覧からの消失を確認する。"""
    change_state(instance_id, 'stop')


def destroy(instance_id: int) -> None:
    """削除要求と一覧からの消失の確認を行う。"""
    change_state(instance_id, 'destroy')


def wait_running(instance_id: int, seconds: float) -> None:
    """起動を確認し、確認できないインスタンスは削除する。"""
    end = time.monotonic() + seconds
    while (remaining := end - time.monotonic()) > 0:
        try:
            state = instance(instance_id, remaining)
            if state is None:
                break
            status = state['actual_status']
        except (OSError, ValueError, KeyError, TypeError, VastError, subprocess.SubprocessError):
            break
        if status == 'running':
            return
        if status in ('stopped', 'exited', 'offline', 'unknown'):
            break
        time.sleep(min(POLL_SECONDS, max(0, end - time.monotonic())))
    message = f'インスタンス {instance_id}: 起動を確認できないため削除します'
    print(message, file=sys.stderr)
    destroy(instance_id)
    raise VastError(message)


def ssh_address(instance_id: int, seconds: float) -> tuple[str, int]:
    """公開IPと割り当て済みSSHポートを取得する。"""
    end = time.monotonic() + seconds
    while (remaining := end - time.monotonic()) > 0:
        state = instance(instance_id, remaining)
        if state is None:
            raise VastError('インスタンスがありません')
        if (state['public_ipaddr'] and state['ports'] and '22/tcp' in state['ports']
                and state['ports']['22/tcp']):
            host = str(ipaddress.ip_address(state['public_ipaddr']))
            port = int(state['ports']['22/tcp'][0]['HostPort'])
            if not 1 <= port <= 65535:
                raise VastError('SSHポートが不正です')
            return host, port
        time.sleep(min(POLL_SECONDS, max(0, end - time.monotonic())))
    raise VastError(f'インスタンス {instance_id}: SSH接続先の割り当てを確認できません')


def ssh_options(port: int, port_flag: str) -> list[str]:
    """SSHとSCPに共通する接続オプションを作る。"""
    return ['-i', str(Path.home() / '.ssh/id_vastai'), port_flag, str(port),
            '-o', 'BatchMode=yes', '-o', 'StrictHostKeyChecking=accept-new',
            '-o', 'ConnectTimeout=20', '-o', 'ServerAliveInterval=30']


def ssh(host: str, port: int, command: str, *, timeout: float | None = None) -> None:
    """SSHでリモートコマンドを実行する。"""
    args = ['ssh', *ssh_options(port, '-p'), f'root@{host}', command]
    if timeout is None:
        subprocess.run(args, check=True)
    else:
        run_timed(args, timeout)


def wait_ssh(instance_id: int, host: str, port: int) -> None:
    """SSHの準備を5秒おきに確認し、5分で打ち切る。"""
    end = time.monotonic() + SSH_SECONDS
    while (remaining := end - time.monotonic()) > 0:
        try:
            ssh(host, port, 'true', timeout=remaining)
            return
        except (OSError, subprocess.SubprocessError):
            print(f'インスタンス {instance_id}: SSHの準備を確認できないため再試行します', file=sys.stderr)
        time.sleep(min(POLL_SECONDS, max(0, end - time.monotonic())))
    raise VastError(f'インスタンス {instance_id}: 5分以内にSSHの準備を確認できません')


def scp(host: str, port: int, destination: str, *sources: Path | str) -> None:
    """指定したファイルとディレクトリをSSH経由で送る。"""
    subprocess.run(['scp', '-r', *ssh_options(port, '-P'), *map(str, sources),
                    f'root@[{host}]:{destination}'], check=True)


def rsync(instance_id: int, source: str, destination: Path) -> None:
    """接続先を照会し直し、コンテナのSSH経由で取得する。"""
    if not destination.is_absolute():
        raise VastError(f'取得先は絶対パスで指定してください: {destination}')
    host, port = ssh_address(instance_id, 600)
    rsync_to(host, port, source, destination)


def rsync_to(host: str, port: int, source: str, destination: Path) -> None:
    """接続先を照会せず、保存済みのSSH接続先から取得する。"""
    if not destination.is_absolute():
        raise VastError(f'取得先は絶対パスで指定してください: {destination}')
    if ':' in host:
        host = f'[{host}]'
    command = shlex.join(['ssh', *ssh_options(port, '-p')])
    run_timed(['rsync', '-a', '-e', command, f'root@{host}:{source}',
               str(destination) + '/'], 3600)


def rsync_push(host: str, port: int, source: Path, destination: str, *, deadline: float) -> None:
    """未送信の教師を、サイズと停止期限から求めた上限内で送る。"""
    # 生成機にあるファイルは転送しないので、作業機側のファイルの合計は送る量の上限になる。
    byte_count = 0
    directories = [os.fspath(source)]
    while directories:
        with os.scandir(directories.pop()) as entries:
            for entry in entries:
                info = entry.stat(follow_symlinks=False)
                if stat.S_ISREG(info.st_mode):
                    byte_count += info.st_size
                elif stat.S_ISDIR(info.st_mode):
                    directories.append(entry.path)
    seconds = transfer_seconds(byte_count, deadline - time.time(),
                               min_bytes_per_second=TEACHER_UPLOAD_MIN_BYTES_PER_SECOND)
    if ':' in host:
        host = f'[{host}]'
    command = shlex.join(['ssh', *ssh_options(port, '-p')])
    run_timed(['rsync', '-a', '--ignore-existing', '-e', command, str(source) + '/',
               f'root@{host}:{destination.rstrip("/")}/'], seconds)


def copy_complete(output: str) -> bool:
    """rsyncの完了行とエラーの有無を確認する。"""
    complete = re.search(r'^total size is [0-9,]+\s+speedup is [0-9,.]+\s*$', output, re.M)
    failed = re.search(r'rsync (?:error|warning):', output)
    return bool(complete and not failed)


def copy(instance_id: int, source: str, destination: Path) -> None:
    """停止中も使えるvastai copyで取得し、転送結果を検査する。"""
    if not destination.is_absolute():
        raise VastError(f'取得先は絶対パスで指定してください: {destination}')
    try:
        output = call(3600, 'copy', '-i', str(Path.home() / '.ssh/id_vastai'),
                      f'C.{instance_id}:{source}', f'local:{destination}/',
                      stderr=subprocess.STDOUT, env={**os.environ, 'LC_ALL': 'C'})
    except subprocess.CalledProcessError as error:
        print(error.stdout, end='')
        print(f'インスタンス {instance_id}: 取得が失敗しました（終了コード {error.returncode}）', file=sys.stderr)
        raise
    print(output, end='')
    if not copy_complete(output):
        raise VastError(f'インスタンス {instance_id}: rsyncの取得完了を確認できません')


def onstart_prefix(deadline: int) -> str:
    """共通テンプレートに停止期限を埋め込む。"""
    if type(deadline) is not int or deadline <= 0:
        raise VastError('停止期限が不正です')
    return Path(__file__).with_name('onstart.sh').read_text().replace('@DEADLINE@', str(deadline))


def cli_error(error: Exception) -> int:
    """エラーを標準エラー出力へ表示し、終了コードに変換する。"""
    print(error, file=sys.stderr)
    if isinstance(error, subprocess.TimeoutExpired):
        return 124
    if isinstance(error, subprocess.CalledProcessError):
        return error.returncode if error.returncode > 0 else 128 - error.returncode
    return 1
