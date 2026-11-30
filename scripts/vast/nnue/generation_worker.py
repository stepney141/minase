#!/usr/bin/env python3
"""生成機で再開できる教師を生成し、別プロセスで学習・診断・補正を実行する。

使い方: python3 /workspace/job/generation_worker.py {run,cpu-info,stop} または train <世代>
generation_chain.pyが本ファイルとworker.jsonを/workspace/job/へ配置する。
job.jsonのnetworkとnetwork_sha256は必須であり、networkを生成器の--eval-fileへ渡す。
job.jsonにrecord_one_inとcheap_nodesがあれば、値を検査して両方を生成器へ渡す。
ネットはコードのバンドルとは別にnetworks/へ転送され、チェックサムは回収時に照合される。
job.jsonを作業の入力とし、teacher/に本、logs/に公開ログ、work/に再開用の出力と追記ログを置く。
本ごとのwork/の内容は公開まで残し、同じ出力先と生成条件で中断後の処理を続ける。
学習はtraining/gen-<世代>/job.jsonを読み、同じディレクトリに成果物とログを置く。
学習のjob.jsonにはcommit、bundle、referenceが必須であり、ステップの前に指定コミットを展開してcheckout.logへ追記する。
doneがnullでないステップは、成功と成果物を確認してfinished/<名前>を作り、再開時はこの目印で完了を判定する。
各ステップの子プロセスの最大常駐メモリは、KiB単位でlogs/<ステップ名>.rusage.jsonへ記録する。
training/直下のgen-*ディレクトリにdoneもexit-statusもない間は、本がなくても待ち時間を数えず、自己停止しない。
作業機との接続が絶えて学習が終わらなければ、起動時スクリプトの絶対期限だけが機械を停止する。
Python 3.11の標準ライブラリだけで動作し、作業機のcommon.pyは必要としない。
"""

import argparse
import fcntl
import hashlib
import json
import os
from pathlib import Path
import shutil
import subprocess
import sys
import time
from typing import Any
import urllib.error
import urllib.request
import zipfile

NVRTC_URL = ('https://files.pythonhosted.org/packages/c3/68/'
             '483a78f5e8f31b08fb1bb671559968c0ca3a065ac7acabfc7cee55214fd6/'
             'nvidia_cuda_nvrtc-13.0.88-py3-none-manylinux2010_x86_64.manylinux_2_12_x86_64.whl')
NVRTC_SHA256 = 'ad9b6d2ead2435f11cbb6868809d2adeeee302e9bb94bcf0539c7a40d80e8575'
NVRTC_LIB = 'nvidia/cu13/lib'


def cpu_info(cgroup: Path) -> dict[str, Any]:
    """cpusetで許されたスレッド数と、cgroupのCPU時間上限を返す。"""
    v2 = cgroup / 'cpu.max'
    v1 = cgroup / 'cpu/cpu.cfs_quota_us'
    if v2.is_file():
        quota, period = v2.read_text().split()
        if int(period) <= 0:
            raise ValueError('cgroupのCPU周期が正数ではありません')
        limit = None if quota == 'max' else int(quota) / int(period)
    elif v1.is_file():
        quota = int(v1.read_text())
        period = int((cgroup / 'cpu/cpu.cfs_period_us').read_text())
        if period <= 0:
            raise ValueError('cgroupのCPU周期が正数ではありません')
        limit = None if quota == -1 else quota / period
    else:
        raise ValueError('cgroupのCPU上限を取得できません')
    if limit is not None and limit <= 0:
        raise ValueError('cgroupのCPU上限が正数ではありません')
    return {'nproc': len(os.sched_getaffinity(0)), 'cpu_limit': limit}


def stop_instance(environ: Path) -> int:
    """コンテナ専用の鍵で停止を要求し、通信失敗と5xxだけを30分まで再試行する。"""
    values = dict(item.split(b'=', 1) for item in environ.read_bytes().split(b'\0') if b'=' in item)
    instance = values[b'CONTAINER_ID'].decode('ascii')
    if not instance.isdecimal():
        raise ValueError('CONTAINER_IDが整数ではありません')
    key = values[b'CONTAINER_API_KEY'].decode('ascii')
    request = urllib.request.Request(
        f'https://console.vast.ai/api/v0/instances/{instance}/',
        data=b'{"state":"stopped"}', method='PUT',
        headers={'Authorization': 'Bearer ' + key, 'Content-Type': 'application/json'})
    end = time.monotonic() + 1800
    while (remaining := end - time.monotonic()) > 0:
        try:
            with urllib.request.urlopen(request, timeout=min(60, remaining)) as response:
                code = response.status
        except urllib.error.HTTPError as error:
            code = error.code
            error.close()
        except (OSError, urllib.error.URLError):
            # 例外の本文には認証情報が含まれ得るので出力しない。
            code = None
        print(f'生成機 {instance}: 停止要求のHTTP応答={code}', flush=True)
        if code is not None:
            if 200 <= code < 300:
                return 0
            if not 500 <= code < 600:
                return 1
        remaining = end - time.monotonic()
        if remaining > 0:
            time.sleep(min(60, remaining))
    print(f'生成機 {instance}: 30分以内に停止を要求できませんでした', file=sys.stderr)
    return 1


def next_book(job: dict[str, Any], root: Path) -> int | None:
    """検査済みでも生成済みでもない、目標範囲内の最小の番号を返す。"""
    skipped = set(job['skip_books'])
    directory = root / 'teacher' / f'gen-{job["generation"]}'
    for number in range(job['target_books']):
        if number not in skipped and not (directory / f'book-{number}.mnsd').is_file():
            return number
    return None


def sync_directory(directory: Path) -> None:
    """ディレクトリ項目の変更をディスクへ書き切る。"""
    descriptor = os.open(directory, os.O_RDONLY)
    try:
        os.fsync(descriptor)
    finally:
        os.close(descriptor)


def publish_log(source: Path, destination: Path) -> None:
    """ログの写しを同期してから一時名から公開名へ改名する。"""
    temporary = destination.with_name(f'.{destination.name}.tmp')
    with source.open('rb') as input_stream, temporary.open('wb') as output_stream:
        shutil.copyfileobj(input_stream, output_stream)
        output_stream.flush()
        os.fsync(output_stream.fileno())
    temporary.replace(destination)


def remove_working_book(directory: Path, log_path: Path) -> None:
    """公開済みの本に対応する作業用ディレクトリと追記ログを消す。"""
    if directory.exists():
        shutil.rmtree(directory)
    log_path.unlink(missing_ok=True)


def clean_published_work(root: Path) -> None:
    """公開した本に対応する作業中の出力だけを起動時に清掃する。"""
    for published in (root / 'teacher').glob('gen-*/book-*.mnsd'):
        generation = root / 'work' / published.parent.name
        remove_working_book(generation / published.stem, generation / f'{published.stem}.log')


def checkout_commit(root: Path, commit: str, bundle: str, reference: str, log: Any) -> Path:
    """bundleから指定コミットを展開してHEADを照合し、作業ツリーを返す。"""
    repository = root / 'minase'
    if not repository.exists():
        subprocess.run(['git', 'init', str(repository)], check=True, stdout=log, stderr=subprocess.STDOUT)
    head = subprocess.run(['git', 'rev-parse', '--verify', 'HEAD'], cwd=repository,
                          text=True, stdout=subprocess.PIPE, stderr=log)
    if head.returncode not in (0, 1, 128):
        head.check_returncode()
    if head.returncode or head.stdout.strip() != commit:
        subprocess.run(['git', 'fetch', bundle, reference], cwd=repository,
                       check=True, stdout=log, stderr=subprocess.STDOUT)
        subprocess.run(['git', 'checkout', '--detach', commit], cwd=repository,
                       check=True, stdout=log, stderr=subprocess.STDOUT)
    actual = subprocess.run(['git', 'rev-parse', 'HEAD'], cwd=repository, check=True,
                            text=True, stdout=subprocess.PIPE, stderr=log).stdout.strip()
    if actual != commit:
        raise ValueError(f'展開したコミットが一致しません: {actual}')
    return repository


def prepare_commit(root: Path, job: dict[str, Any], log: Any) -> Path:
    """指定コミットを展開し、起動後の最初の本の前に生成器をビルドする。"""
    repository = checkout_commit(root, job['commit'], job['bundle'], job['reference'], log)
    # HEADの更新後にビルドが中断していても、古いバイナリを再利用しない。
    subprocess.run(['cargo', 'build', '--release', '--locked', '--bin', 'minase'],
                   cwd=repository, check=True, stdout=log, stderr=subprocess.STDOUT)
    return repository


def generate_book(root: Path, job: dict[str, Any], number: int, prepared: str | None) -> str:
    """固定した出力先で本を再開し、追記ログ、本の順に公開する。"""
    generation = job['generation']
    logs = root / 'logs' / f'gen-{generation}'
    teacher = root / 'teacher' / f'gen-{generation}'
    work = root / 'work' / f'gen-{generation}'
    directory = work / f'book-{number}'
    log_path = work / f'book-{number}.log'
    logs.mkdir(parents=True, exist_ok=True)
    teacher.mkdir(parents=True, exist_ok=True)
    directory.mkdir(parents=True, exist_ok=True)
    output = directory / 'teacher.mnsd'
    try:
        with log_path.open('a') as log:
            for key in ('chunk_games', 'network', 'network_sha256'):
                if key not in job:
                    raise ValueError(f'生成のジョブに{key}がありません')
            sparse_fields = ('record_one_in', 'cheap_nodes')
            sparse = [key for key in sparse_fields if key in job]
            if sparse:
                if len(sparse) != 2:
                    raise ValueError('record_one_inとcheap_nodesは両方指定するか両方省略してください')
                k, n = (job[key] for key in sparse)
                if type(k) is not int or not 2 <= k < 2**64:
                    raise ValueError('record_one_inは2以上2^64未満の整数にしてください')
                nodes = job['nodes']
                if type(n) is not int or type(nodes) is not int or not 1 <= n < min(nodes, 2**32):
                    raise ValueError('cheap_nodesは1以上、nodesと2^32のいずれよりも小さい整数にしてください')
            repository = root / 'minase'
            if prepared != job['commit']:
                repository = prepare_commit(root, job, log)
            command = [str(repository / 'target/release/minase'), 'data', 'selfplay', 'generate',
                       '--eval-file', job['network'], '--output-dir', str(directory),
                       '--seed', str(job['generation_seed'] + job['book_step'] * number)]
            for key in ('games', 'nodes', 'random_moves', 'concurrency', 'max_ply', 'hash_mb', 'chunk_games', *sparse):
                command.extend(['--' + key.replace('_', '-'), str(job[key])])
            subprocess.run(command, cwd=repository, check=True, stdout=log, stderr=subprocess.STDOUT)
        if not output.is_file():
            raise ValueError('生成が成功しましたが、本がありません')
        publish_log(log_path, logs / f'book-{number}.log')
        output.replace(teacher / f'book-{number}.mnsd')
        sync_directory(logs)
        sync_directory(teacher)
    except Exception as error:
        with log_path.open('a') as log:
            log.write(f'\n生成失敗: {error}\n')
        publish_log(log_path, logs / f'book-{number}.failed.log')
        sync_directory(logs)
        raise
    remove_working_book(directory, log_path)
    return job['commit']


def write_exit_status(directory: Path, code: int) -> None:
    """終了コードは完成した1行だけを公開する。"""
    temporary = directory / '.exit-status.tmp'
    temporary.write_text(f'{code}\n')
    temporary.replace(directory / 'exit-status')


def install_nvrtc(root: Path) -> Path:
    """固定したホイールのSHA-256を検証し、CUDAの実行時コンパイラを配置する。"""
    directory = root / 'nvrtc'
    library = directory / NVRTC_LIB
    if (directory / 'complete').is_file():
        return library
    if directory.exists():
        shutil.rmtree(directory)
    directory.mkdir()
    wheel = directory / 'nvrtc.whl'
    with urllib.request.urlopen(NVRTC_URL, timeout=60) as response, wheel.open('wb') as stream:
        shutil.copyfileobj(response, stream)
    with wheel.open('rb') as stream:
        checksum = hashlib.file_digest(stream, 'sha256').hexdigest()
    if checksum != NVRTC_SHA256:
        raise ValueError('NVRTCホイールのSHA-256が一致しません')
    with zipfile.ZipFile(wheel) as archive:
        archive.extractall(directory)
    (library / 'libnvrtc.so').symlink_to('libnvrtc.so.13')
    wheel.unlink()
    (directory / 'complete').touch()
    return library


def run_training(root: Path, generation: int) -> int:
    """ロックを子プロセスへ継承し、finishedの目印があるステップを飛ばす。

    最大常駐メモリはステップが失敗しても記録し、再開でやり直した場合は最後の実行の値で上書きする。
    """
    directory = root / 'training' / f'gen-{generation}'
    logs = directory / 'logs'
    logs.mkdir(parents=True, exist_ok=True)
    with (directory / 'lock').open('w') as lock:
        try:
            fcntl.flock(lock, fcntl.LOCK_EX | fcntl.LOCK_NB)
        except BlockingIOError:
            return 0
        if (directory / 'done').is_file() or (directory / 'exit-status').is_file():
            return 0
        try:
            job = json.loads((directory / 'job.json').read_text())
            with (logs / 'checkout.log').open('a') as log:
                repository = checkout_commit(root, job['commit'], job['bundle'], job['reference'], log)
            library = install_nvrtc(root)
            environment = os.environ.copy()
            search_path = str(library)
            if 'LD_LIBRARY_PATH' in environment and environment['LD_LIBRARY_PATH']:
                search_path += os.pathsep + environment['LD_LIBRARY_PATH']
            environment['LD_LIBRARY_PATH'] = search_path
            for step in job['steps']:
                done = Path(step['done']) if step['done'] is not None else None
                finished = directory / 'finished' / step['name']
                if done is not None and finished.is_file():
                    continue
                command = list(step['command'])
                if step['resume_file'] is not None and Path(step['resume_file']).is_file():
                    command.extend(step['resume_args'])
                elif step['clean'] is not None:
                    clean = Path(step['clean'])
                    if clean.exists():
                        shutil.rmtree(clean)
                with (logs / f'{step["name"]}.log').open('a') as log:
                    with subprocess.Popen(command, cwd=repository, env=environment, stdout=log,
                                          stderr=subprocess.STDOUT, pass_fds=(lock.fileno(),)) as process:
                        _, status, usage = os.wait4(process.pid, 0)
                        # wait4で回収済みなので、Popenが再び待機しないよう終了状態を設定する。
                        process.returncode = os.waitstatus_to_exitcode(status)
                (logs / f'{step["name"]}.rusage.json').write_text(json.dumps({'max_rss_kib': usage.ru_maxrss}) + '\n')
                if process.returncode:
                    raise subprocess.CalledProcessError(process.returncode, command)
                if done is not None:
                    if not done.is_file():
                        raise ValueError(f'ステップ{step["name"]}が成功しましたが、完了ファイルがありません: {done}')
                    finished.parent.mkdir(exist_ok=True)
                    finished.touch()
            temporary = directory / '.done.tmp'
            temporary.write_text('done\n')
            temporary.replace(directory / 'done')
            return 0
        except Exception as error:
            print(f'学習作業を停止します: {error}', file=sys.stderr)
            code = 1
            if isinstance(error, subprocess.CalledProcessError):
                code = error.returncode if error.returncode > 0 else 128 - error.returncode
            write_exit_status(directory, code)
            return code


def run_worker(root: Path) -> int:
    """未公開の出力を残して本を再開し、仕事が途絶えたら自己停止する。"""
    (root / 'logs').mkdir(parents=True, exist_ok=True)
    try:
        work = root / 'work'
        work.mkdir(exist_ok=True)
        clean_published_work(root)
        (root / 'logs/exit-status').unlink(missing_ok=True)
        config = json.loads((root / 'worker.json').read_text())
        idle_limit = config['idle_limit_seconds']
        if idle_limit <= 0:
            raise ValueError('仕事を待つ上限秒数は正数にしてください')
        idle_since = time.monotonic()
        prepared = None
        while True:
            path = root / 'job.json'
            if path.is_file():
                job = json.loads(path.read_text())
                for key in ('reference', 'network', 'network_sha256'):
                    if key not in job:
                        raise ValueError(f'生成のジョブに{key}がありません')
                number = next_book(job, root)
                if number is not None:
                    prepared = generate_book(root, job, number, prepared)
                    idle_since = time.monotonic()
                    continue
            if any(directory.is_dir() and not (directory / 'done').is_file()
                   and not (directory / 'exit-status').is_file() for directory in (root / 'training').glob('gen-*')):
                idle_since = None
                time.sleep(2)
                continue
            now = time.monotonic()
            if idle_since is None:
                idle_since = now
            remaining = idle_limit - (now - idle_since)
            if remaining <= 0:
                print('次の本が指定されないまま待ち時間の上限に達したため、自己停止します', flush=True)
                code = stop_instance(Path('/proc/1/environ'))
                if code:
                    write_exit_status(root / 'logs', code)
                return code
            time.sleep(min(2, remaining))
    except Exception as error:
        print(f'生成作業を停止します: {error}', file=sys.stderr)
        code = 1
        if isinstance(error, subprocess.CalledProcessError):
            code = error.returncode if error.returncode > 0 else 128 - error.returncode
        write_exit_status(root / 'logs', code)
        return code


def main(argv: list[str]) -> int:
    """教師の生成、学習、CPU照会、または停止を実行する。"""
    parser = argparse.ArgumentParser(description=__doc__)
    sub = parser.add_subparsers(dest='command', required=True)
    for name in ('run', 'cpu-info', 'stop'):
        sub.add_parser(name)
    train = sub.add_parser('train')
    train.add_argument('generation', type=int)
    args = parser.parse_args(argv)
    try:
        if args.command == 'cpu-info':
            print(json.dumps(cpu_info(Path('/sys/fs/cgroup'))))
            return 0
        if args.command == 'stop':
            return stop_instance(Path('/proc/1/environ'))
        if args.command == 'train':
            return run_training(Path(__file__).resolve().parent, args.generation)
        return run_worker(Path('/workspace/job'))
    except Exception as error:
        print(f'生成機の操作に失敗しました: {error}', file=sys.stderr)
        return 1


if __name__ == '__main__':
    sys.exit(main(sys.argv[1:]))
