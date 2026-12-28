#!/usr/bin/env python3
"""vast.ai共通処理の外部コマンドと状態確認を検査する。

使い方: python3 scripts/vast/common/test_common.py
指示書の状態遷移、転送完了、時間制限、排他制御を偽コマンドで確かめる。
"""

from contextlib import nullcontext, redirect_stdout, redirect_stderr
import hashlib
import io
import json
import os
from pathlib import Path
import shlex
import select
import shutil
import signal
import subprocess
import sys
import tempfile
import time
from types import SimpleNamespace
import unittest
from unittest.mock import patch

sys.path.insert(0, str(Path(__file__).resolve().parent))
import common

REAL_RUN, REAL_POPEN = subprocess.run, subprocess.Popen

FAKE = r'''#!/usr/bin/env python3
import json, os, shutil, sys
from pathlib import Path
name = Path(sys.argv[0]).name
root = Path(os.environ['FAKE_ROOT'])
with (root / 'calls.jsonl').open('a') as log:
    log.write(json.dumps([name, *sys.argv[1:]]) + '\n')
path = root / 'responses.json'
responses = json.loads(path.read_text())
if not responses:
    sys.exit('予定外の呼び出し: ' + str(sys.argv))
response = responses.pop(0)
path.write_text(json.dumps(responses))
assert response['tool'] == name, (response, sys.argv)
assert sys.argv[1:1 + len(response['prefix'])] == response['prefix'], (response, sys.argv)
if 'transfer' in response:
    source = sys.argv[-2].split(':', 1)[1]
    destination = Path(sys.argv[-1].removeprefix('local:'))
    source_path = Path(response['transfer']) / source.removeprefix('/workspace/job/')
    target = destination if source.endswith('/') else destination / source_path.name
    shutil.copytree(source_path, target, dirs_exist_ok=True)
if 'upload' in response:
    destination = Path(response['upload'])
    destination.mkdir(exist_ok=True)
    for source in sys.argv[14:-1]:
        path = Path(source)
        if path.is_file():
            shutil.copy2(path, destination / path.name)
if 'signal_parent' in response:
    import signal
    def finish(signum, frame):
        (root / 'child-signal').write_text(str(signum))
        sys.exit(0)
    signal.signal(signal.SIGTERM, finish)
    signal.signal(signal.SIGINT, finish)
    os.kill(os.getppid(), response['signal_parent'])
    signal.pause()
print(response['stdout'], end='')
print(response['stderr'], end='', file=sys.stderr)
sys.exit(response['code'])
'''


class FakeCommands:
    """PATHで差し替えたコマンドへ応答を渡し、呼び出しを記録する。"""

    def __init__(self, root: Path) -> None:
        """空の応答列とコマンド群を作る。"""
        self.root = root
        self.bin = root / 'bin'
        self.bin.mkdir()
        for name in ('vastai', 'ssh', 'scp', 'rsync', 'git', 'cargo', 'rustc', 'minase'):
            path = self.bin / name
            path.write_text(FAKE)
            path.chmod(0o755)
        self.responses: list[dict] = []
        (root / 'responses.json').write_text('[]')
        self.environment = patch.dict(os.environ, {'PATH': str(self.bin) + os.pathsep + os.environ['PATH'],
                                                   'FAKE_ROOT': str(root)})

    def add(self, tool: str, prefix: list[str], stdout: str = '', code: int = 0,
            stderr: str = '', **extra: object) -> None:
        """次の外部コマンドの応答を追加する。"""
        self.responses.append(dict(tool=tool, prefix=prefix, stdout=stdout, code=code, stderr=stderr, **extra))
        (self.root / 'responses.json').write_text(json.dumps(self.responses))

    def calls(self) -> list[list[str]]:
        """記録された外部コマンドの引数を返す。"""
        path = self.root / 'calls.jsonl'
        return [json.loads(line) for line in path.read_text().splitlines()] if path.exists() else []

    def remaining(self) -> list[dict]:
        """まだ実行されていない応答を返す。"""
        return json.loads((self.root / 'responses.json').read_text())


def state(status: str, intended: str = 'running') -> dict:
    """照会応答として使用する1台分の状態を作る。"""
    return {'id': 17, 'label': 'test', 'actual_status': status, 'intended_status': intended,
            'public_ipaddr': '192.0.2.1', 'ports': {'22/tcp': [{'HostPort': '2222'}]}}


def assert_onstart(case, script, deadline, worker, arguments, *, publishes_pid=False):
    """Run the uploaded shell with a local worker and a fake self-stop endpoint."""
    root = case.root / 'local-onstart'
    commands = root / 'bin'
    commands.mkdir(parents=True)
    for name in ('bash', 'mkdir', 'nohup', 'setsid'):
        (commands / name).symlink_to(shutil.which(name))
    (commands / 'python3').symlink_to(sys.executable)
    for name in ('chmod', 'chown', 'touch'):
        (commands / name).symlink_to(shutil.which('true'))

    def executable(name, body):
        path = commands / name
        path.write_text(f'#!{sys.executable}\nimport sys, time\nfrom pathlib import Path\n' + body)
        path.chmod(0o755)

    executable('date', f"print({deadline - 123} if sys.argv[1:] == ['+%s'] else '2030-01-01T00:00:00Z')\n")
    executable('sleep', "if sys.argv[1:] == ['2']:\n"
               "    Path('waiting').touch()\n    time.sleep(0.01)\n"
               "else:\n    Path('delay').write_text(sys.argv[1])\n")
    executable('curl', "import json\n"
               "request = Path('stop-request.tmp')\n"
               "request.write_text(json.dumps(sys.argv[1:]))\n"
               "request.replace('stop-request')\nprint(200)\n")
    (root / worker).write_text("import json, os, sys\nfrom pathlib import Path\n"
                               "with Path('jobs').open('a') as stream:\n"
                               "    print(json.dumps([os.getpid(), sys.argv[1:]]), file=stream)\n")

    def wait_for(predicate, name):
        limit = time.monotonic() + 5
        while not predicate() and time.monotonic() < limit:
            time.sleep(0.01)
        case.assertTrue(predicate(), f'missing {name}')

    case.assertLessEqual(len(script), 4048)
    script = script.replace('/workspace/job/', str(root) + '/')
    env = {'PATH': str(commands), 'CONTAINER_ID': '17', 'CONTAINER_API_KEY': 'offline-test-key'}
    with patch.object(subprocess, 'Popen', REAL_POPEN):
        REAL_RUN(['bash', '-n'], input=script, text=True, env=env, check=True, timeout=5)
        REAL_RUN(['bash'], input=script, text=True, env=env, cwd=root, check=True, timeout=5)
    marker, jobs = root / 'started', root / 'jobs'
    try:
        wait_for((root / 'waiting').exists, 'start wait')
        case.assertFalse(jobs.exists())
        pid = int((root / 'worker.pid').read_text()) if publishes_pid else None
    finally:
        marker.touch()
    stop_request = root / 'stop-request'
    wait_for(stop_request.exists, 'self-stop request')
    flags = json.loads(stop_request.read_text())
    case.assertEqual(flags[-1], 'https://console.vast.ai/api/v0/instances/17/')
    for flag, expected in (('-X', 'PUT'), ('-d', '{"state":"stopped"}')):
        case.assertIn(flag, flags)
        case.assertEqual(flags[flags.index(flag) + 1], expected)
    headers = [value for option, value in zip(flags, flags[1:]) if option == '-H']
    case.assertIn('Authorization: Bearer offline-test-key', headers)
    case.assertEqual((root / 'delay').read_text(), '123')
    wait_for(lambda: jobs.exists() and jobs.stat().st_size, 'worker log')
    rows = [json.loads(line) for line in jobs.read_text().splitlines()]
    case.assertEqual([args for _, args in rows], [arguments])
    if publishes_pid:
        case.assertGreater(pid, 0)
        case.assertEqual(rows[0][0], pid)


def cli_response(command, code, stream, message):
    stdout, stderr = (message, '') if stream == 'stdout' else ('', message)
    if code:
        return subprocess.CalledProcessError(code, command, output=stdout, stderr=stderr)
    return subprocess.CompletedProcess(command, 0, stdout, stderr)


class CommonTests(unittest.TestCase):
    """指示書の共通操作の契約を実際の子プロセスで検証する。"""

    def setUp(self) -> None:
        """偽コマンドと短い検査間隔を準備する。"""
        self.temporary = tempfile.TemporaryDirectory()
        self.addCleanup(self.temporary.cleanup)
        self.root = Path(self.temporary.name)
        self.fake = FakeCommands(self.root)
        self.fake.environment.start()
        self.addCleanup(self.fake.environment.stop)
        self.enterContext(patch.object(common, 'POLL_SECONDS', 0))
        self.enterContext(redirect_stdout(io.StringIO()))
        self.enterContext(redirect_stderr(io.StringIO()))

    def show(self, states: list[dict]) -> None:
        """状態照会への応答を予約する。"""
        self.fake.add('vastai', ['show', 'instances', '--raw'], json.dumps(states))

    def test_ids_instance_and_create(self) -> None:
        """ラベルとIDで選び、作成応答の正のIDを返す。"""
        self.show([state('running')])
        self.show([])
        self.fake.add('vastai', ['create', 'instance', '42'], '{"new_contract": 18}')
        self.assertEqual(common.ids('test'), [17])
        self.assertIsNone(common.instance(17, 2))
        self.assertEqual(common.create('42', 'label', self.root / 'start', 'rust:1.90.0-bookworm', 50), 18)
        self.assertFalse(self.fake.remaining())

    def test_bad_create_response_and_duplicate_instance(self) -> None:
        """不正な作成IDと重複するインスタンスIDを拒否する。"""
        for value in (True, 0, -1, '17'):
            self.fake.add('vastai', ['create'], json.dumps({'new_contract': value}))
        self.show([state('running'), state('running')])
        for _ in range(4):
            with self.assertRaises(common.VastError):
                common.create('42', 'label', self.root / 'start', 'rust:1.90.0-bookworm', 50)
        with self.assertRaises(common.VastError):
            common.instance(17, 2)

    def test_stop_requires_both_status_fields(self) -> None:
        """要求成功だけでは終わらず、実状態と予定状態が停止になるまで照会する。"""
        self.fake.add('vastai', ['stop', 'instance', '17'])
        self.show([state('running', 'stopped')])
        self.show([state('stopped', 'running')])
        self.show([state('exited', 'stopped')])
        common.stop(17)
        self.assertFalse(self.fake.remaining())

    def test_stop_confirms_already_deleted_instance(self) -> None:
        """一覧から既に消えているインスタンスへの停止確認は10分待たずに完了する。"""
        self.fake.add('vastai', ['stop', 'instance', '17'], stderr='Failed with error 404: Instance 17 not found.\n')
        self.show([])
        now = 0

        def fail_sleep(_seconds):
            raise AssertionError('削除済みインスタンスの停止確認で待機してはならない')

        with patch.object(common, 'time', SimpleNamespace(monotonic=lambda: now, sleep=fail_sleep)):
            common.stop(17)
        self.assertFalse(self.fake.remaining())

    def test_malformed_instance_listing_does_not_confirm_stop_or_destroy(self) -> None:
        """配列でない一覧やid欠損の応答を停止または削除の確認済みとみなさない。"""
        for payload in ('{}', '""', '[{"id": null}]', '[{}]'):
            for action in ('stop', 'destroy'):
                with self.subTest(payload=payload, action=action):
                    self.fake.responses = []
                    self.fake.add('vastai', [action, 'instance', '17'])
                    self.fake.add('vastai', ['show', 'instances', '--raw'], payload)
                    with self.assertRaisesRegex(common.VastError, '状態照会'):
                        getattr(common, action)(17)
                    self.assertFalse(self.fake.remaining())

    def test_destroy_requires_disappearance(self) -> None:
        """削除要求の後も一覧に残っている間は成功しない。"""
        self.fake.add('vastai', ['destroy', 'instance', '17', '-y'])
        self.show([state('stopped', 'stopped')])
        self.show([])
        common.destroy(17)
        self.assertFalse(self.fake.remaining())

    def test_unconfirmed_operations_fail(self) -> None:
        """確認時間を使い切った停止と削除を失敗にする。"""
        for action in ('stop', 'destroy'):
            with self.subTest(action=action):
                self.fake.responses = []
                self.fake.add('vastai', [action, 'instance', '17'])
                self.show([state('running')])
                now = 0

                def sleep(seconds):
                    nonlocal now
                    now += seconds

                with patch.object(common, 'POLL_SECONDS', 600), \
                        patch.object(common, 'time', SimpleNamespace(monotonic=lambda: now, sleep=sleep)):
                    with self.assertRaisesRegex(common.VastError, '10分以内'):
                        getattr(common, action)(17)
                self.assertEqual(now, 600)
                self.assertFalse(self.fake.remaining())

    def test_query_failure_does_not_confirm_stop(self) -> None:
        """状態の照会に失敗しても停止済みとみなさない。"""
        self.fake.add('vastai', ['stop'])
        self.fake.add('vastai', ['show'], code=1)
        with self.assertRaisesRegex(common.VastError, '状態照会'):
            common.stop(17)

    def test_failed_start_destroys(self) -> None:
        """起動不能の状態では削除し、その消失を確認してから失敗する。"""
        for status in ('stopped', 'exited', 'offline', 'unknown'):
            with self.subTest(status=status):
                self.fake.responses = []
                self.show([state(status)])
                self.fake.add('vastai', ['destroy', 'instance', '17', '-y'])
                self.show([])
                with self.assertRaises(common.VastError):
                    common.wait_running(17, 2)
                self.assertFalse(self.fake.remaining())

    def test_loading_then_running(self) -> None:
        """読込中から稼働中になれば削除せず成功する。"""
        self.show([state('loading')])
        self.show([state('running')])
        common.wait_running(17, 2)
        self.assertFalse(self.fake.remaining())

    def test_ssh_retry_and_transfer_arguments(self) -> None:
        """SSHの再試行と、SCPとrsyncの接続先を検証する。"""
        self.fake.add('ssh', ['-i'], code=1)
        self.fake.add('ssh', ['-i'])
        self.fake.add('scp', ['-r'])
        self.show([state('running')])
        self.fake.add('rsync', ['-a', '-e'])
        common.wait_ssh(17, '192.0.2.1', 2222)
        common.scp('192.0.2.1', 2222, '/workspace/job/', self.root / 'file with spaces')
        common.rsync(17, '/workspace/job/logs/', self.root / 'logs')
        calls = self.fake.calls()
        self.assertEqual(calls[2][-2:], [str(self.root / 'file with spaces'), 'root@[192.0.2.1]:/workspace/job/'])
        self.assertEqual(calls[-1][-2:], ['root@192.0.2.1:/workspace/job/logs/', str(self.root / 'logs') + '/'])
        self.assertFalse(self.fake.remaining())

    def test_copy_requires_completion_without_rsync_errors(self) -> None:
        """終了コード0でも完了行がなければ失敗し、エラーや警告を拒否する。"""
        outputs = ('total size is 1,234  speedup is 2.50\n', 'sending incremental file list\n',
                   'total size is 1,234  speedup is 2.50\nrsync error: failed\n',
                   'total size is 1,234  speedup is 2.50\nrsync warning: skipped\n')
        for output in outputs:
            self.fake.add('vastai', ['copy'], output)
        common.copy(17, '/workspace/job/logs/', self.root)
        for _ in range(3):
            with self.assertRaises(common.VastError):
                common.copy(17, '/workspace/job/logs/', self.root)
        self.assertFalse(self.fake.remaining())

    def test_rsync_to_uses_saved_address_without_account_query(self) -> None:
        """保存済みのIPv4とIPv6の接続先を使い、口座への照会を行わない。"""
        for host, expected in (('192.0.2.1', '192.0.2.1'), ('2001:db8::1', '[2001:db8::1]')):
            self.fake.add('rsync', ['-a', '-e'])
            common.rsync_to(host, 2222, '/workspace/job/teacher/', self.root / 'received')
            self.assertEqual(self.fake.calls()[-1][-2:],
                             [f'root@{expected}:/workspace/job/teacher/', str(self.root / 'received') + '/'])
        self.assertEqual([call[0] for call in self.fake.calls()], ['rsync', 'rsync'])
        with self.assertRaises(common.VastError):
            common.rsync_to('192.0.2.1', 2222, '/workspace/job/teacher/', Path('relative'))

    def test_rsync_to_preserves_failure(self) -> None:
        """転送元がまだない場合も終了コード23を呼び出し元へ返す。"""
        self.fake.add('rsync', ['-a', '-e'], code=23)
        with self.assertRaises(subprocess.CalledProcessError) as raised:
            common.rsync_to('192.0.2.1', 2222, '/workspace/job/teacher/', self.root / 'received')
        self.assertEqual(raised.exception.returncode, 23)

    def test_rsync_push_ignores_existing_files_and_uses_saved_ssh_address(self) -> None:
        """生成機への送信には既存ファイルの保護、末尾のスラッシュ、保存済みの接続先を指定する。"""
        source = self.root / 'books with spaces'
        source.mkdir()
        (source / 'book-0.mnsd').write_bytes(b'teacher')
        for host, expected in (('192.0.2.1', '192.0.2.1'), ('2001:db8::1', '[2001:db8::1]')):
            with self.subTest(host=host):
                self.fake.add('rsync', [])
                with patch.object(common.time, 'time', return_value=1000):
                    common.rsync_push(host, 2222, source, '/workspace/job/teacher/gen-1/', deadline=4600)
                call = self.fake.calls()[-1]
                self.assertEqual(call[:4], ['rsync', '-a', '--ignore-existing', '-e'])
                self.assertEqual(shlex.split(call[4]),
                                 ['ssh', '-i', str(Path.home() / '.ssh/id_vastai'), '-p', '2222',
                                  '-o', 'BatchMode=yes', '-o', 'StrictHostKeyChecking=accept-new',
                                  '-o', 'ConnectTimeout=20', '-o', 'ServerAliveInterval=30'])
                self.assertEqual(call[-2:], [str(self.root / 'books with spaces') + '/',
                                            f'root@{expected}:/workspace/job/teacher/gen-1/'])
        self.assertEqual([call[0] for call in self.fake.calls()], ['rsync', 'rsync'])

    def test_teacher_upload_budget_covers_measured_throughput_and_reserves_cleanup(self) -> None:
        source = self.root / 'teachers'
        nested = source / 'more'
        nested.mkdir(parents=True)
        small = self.root / 'small-upload'
        small.mkdir()
        for path, size in ((source / 'book-0.mnsd', 4_000_000_000),
                           (nested / 'book-1.mnsd', 3_300_000_000),
                           (small / 'book-0.mnsd', 53_000_000)):
            with path.open('wb') as book:
                book.truncate(size)
        today = 2_000_000_000
        for books, available, duration, expected in (
            (source, 18_000, 9_360, 'complete'),    # 7.3 GB at about 0.78 MB/s
            (source, 18_000, 14_720, 'complete'),
            (source, 18_000, 14_721, 'timeout'),
            (source, 12_600, 12_000, 'complete'),
            (source, 12_600, 12_001, 'timeout'),
            (small, 3_600, 226, 'complete'),       # 53 MB at 0.5 MB/s + 120 s
            (small, 3_600, 227, 'timeout'),
        ):
            with self.subTest(books=books.name, available=available, duration=duration):
                argv = ['rsync']
                finished = []

                def communicate(*, timeout):
                    if finished:
                        return '', ''
                    if duration > timeout:
                        finished.append('timeout')
                        raise subprocess.TimeoutExpired(argv, timeout)
                    finished.append('complete')
                    return '', ''

                process = SimpleNamespace(pid=123, returncode=0, communicate=communicate)
                with (
                    patch.object(common.time, 'time', return_value=today),
                    patch.object(subprocess, 'Popen', return_value=nullcontext(process)),
                    patch.object(common.os, 'killpg'),
                ):
                    observed = 'complete'
                    try:
                        common.rsync_push('192.0.2.1', 2222, books, '/workspace/job/teacher/gen-1',
                                          deadline=today + available)
                    except subprocess.TimeoutExpired:
                        observed = 'timeout'
                self.assertEqual((observed, finished), (expected, [expected]))

    def test_nonzero_copy_exit_is_preserved(self) -> None:
        """完了行があっても外部コマンドの失敗を伝える。"""
        self.fake.add('vastai', ['copy'], 'total size is 1 speedup is 1\n', code=23)
        with self.assertRaises(subprocess.CalledProcessError) as raised:
            common.copy(17, '/workspace/job/logs/', self.root)
        self.assertEqual(raised.exception.returncode, 23)

    def test_timeout_terminates_child_and_descendant_before_propagating(self) -> None:
        """時間超過では子とその子孫の両方を終了し、失敗として返す。"""
        executable = self.fake.bin / 'vastai'
        executable.write_text(
            f'#!{sys.executable}\n'
            'import os, signal, subprocess, sys\n'
            'with subprocess.Popen([sys.executable, "-c", '
            '"import os, signal; print(os.getpid(), flush=True); signal.pause()"], '
            'stdout=subprocess.PIPE, text=True) as child:\n'
            '    print(os.getpid(), child.stdout.readline().strip(), flush=True)\n'
            '    signal.pause()\n'
        )
        pids = []
        first_timeouts = []
        expired = subprocess.TimeoutExpired(['vastai', 'show', 'instances'], 60)

        def kill_if_running(descriptor):
            try:
                signal.pidfd_send_signal(descriptor, signal.SIGKILL)
            except ProcessLookupError:
                pass

        def start(*args, **kwargs):
            process = REAL_POPEN(*args, **kwargs)
            self.addCleanup(process.wait, 5)
            self.addCleanup(process.kill)
            self.addCleanup(process.stdout.close)
            self.addCleanup(process.stderr.close)
            self.assertTrue(select.select([process.stdout], [], [], 5)[0], 'child was not ready')
            parent, descendant = map(int, process.stdout.readline().split())
            self.assertEqual(parent, process.pid)
            for pid in (parent, descendant):
                descriptor = os.pidfd_open(pid)
                pids.append(descriptor)
                self.addCleanup(os.close, descriptor)
                self.addCleanup(kill_if_running, descriptor)
            communicate = process.communicate

            def expire_once(*args, **kwargs):
                process.communicate = communicate
                first_timeouts.append(kwargs.get('timeout'))
                raise expired

            process.communicate = expire_once
            return process

        with patch.object(subprocess, 'Popen', side_effect=start):
            with self.assertRaises(subprocess.TimeoutExpired) as raised:
                common.call(60, 'show', 'instances')
        self.assertIs(raised.exception, expired)
        self.assertEqual(first_timeouts, [60])
        self.assertEqual(len(pids), 2)
        for descriptor in pids:
            self.assertEqual(select.select([descriptor], [], [], 2)[0], [descriptor])

    def test_session_lock_is_exclusive(self) -> None:
        """同一セッションの競合を拒み、解放後は取得できる。"""
        path = self.root / '.lock'
        with common.session_lock(path):
            with self.assertRaisesRegex(common.VastError, '同じセッションの起動または取得が実行中です'):
                with common.session_lock(path):
                    self.fail('競合するロックを取得しました')
        with common.session_lock(path):
            pass


class TeacherCommonTests(unittest.TestCase):
    """フェーズ1の入札、CLI応答、転送上限、および受け入れ条件を検証する。"""

    def test_network_identity_includes_header_and_all_weight_blocks(self) -> None:
        """両構造とも、版番号から最後の重みまでの全バイトで識別する。"""
        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory) / 'network.bin'
            for version in (0x7AF32F21, 0x7AF32F16):
                data = version.to_bytes(4, 'little') + bytes(1024 * 1024) + b'last weights'
                path.write_bytes(data)
                expected = hashlib.sha256(data).hexdigest()
                self.assertEqual(common.file_sha256(path), expected)
                for offset in (0, len(data) - 1):
                    changed = bytearray(data)
                    changed[offset] ^= 1
                    path.write_bytes(changed)
                    self.assertNotEqual(common.file_sha256(path), expected)
            path.unlink()
            with self.assertRaises(FileNotFoundError):
                common.file_sha256(path)

    def test_plain_rate_limit_errors_retry_then_confirm_stop_or_deletion(self) -> None:
        for action in ('stop', 'destroy'):
            with self.subTest(action=action):
                command = ['vastai', action, 'instance', '17']
                if action == 'destroy':
                    command.append('-y')
                instance = [] if action == 'destroy' else [state('stopped', 'stopped')]
                show = ['vastai', 'show', 'instances', '--raw']
                message = 'Failed with error 429: API requests too frequent\n'
                replies = [cli_response(command, 1, 'stderr', message),
                           cli_response(command, 0, 'stdout', 'accepted\n'),
                           cli_response(show, 0, 'stdout', json.dumps(instance))]
                with patch.object(common, 'run_timed', side_effect=replies) as run, \
                        patch.object(common.time, 'sleep') as sleep, redirect_stderr(io.StringIO()):
                    common.change_state(17, action)
                self.assertEqual([call.args[0] for call in run.call_args_list], [command, command, show])
                sleep.assert_called_once_with(60)

    def test_rate_limit_on_either_stream_retries_four_times_then_fails(self) -> None:
        command = ['vastai', 'show', 'instances', '--raw']
        for message in ('{"status_code": 429}', 'Failed with error 429: too frequent\n'):
            for stream in ('stdout', 'stderr'):
                for code in (0, 1):
                    with self.subTest(message=message, stream=stream, code=code):
                        reply = cli_response(command, code, stream, message)
                        with patch.object(common, 'run_timed', side_effect=[reply] * 5) as run, \
                                patch.object(common.time, 'sleep') as sleep, redirect_stderr(io.StringIO()):
                            with self.assertRaisesRegex(common.RateLimitExceeded, '429'):
                                common.call(60, *command[1:])
                        self.assertEqual([call.args[0] for call in run.call_args_list], [command] * 5)
                        self.assertEqual([call.args for call in sleep.call_args_list], [(60,)] * 4)
        message = '{"status_code": 429}\n'
        warning = '照会が完了しました\n'
        errors = io.StringIO()
        with patch.object(common, 'run_timed', side_effect=[
                cli_response(command, 1, 'stderr', message),
                subprocess.CompletedProcess(command, 0, '[]', warning)]), \
                patch.object(common.time, 'sleep') as sleep, redirect_stderr(errors):
            self.assertEqual(common.call(60, *command[1:]), '[]')
        sleep.assert_called_once_with(60)
        self.assertEqual(errors.getvalue(), message + warning)

    def test_authentication_expiry_on_either_stream_never_retries(self) -> None:
        command = ['vastai', 'show', 'instances', '--raw']
        text = 'Failed with error 401: Two Factor Authentication\n'
        for message in (text, '{"status_code": 401}'):
            for stream in ('stdout', 'stderr'):
                for code in (0, 1):
                    with self.subTest(message=message, stream=stream, code=code):
                        reply = cli_response(command, code, stream, message)
                        with patch.object(common, 'run_timed', side_effect=[reply]) as run, \
                                patch.object(common.time, 'sleep') as sleep, redirect_stderr(io.StringIO()):
                            with self.assertRaises(common.AuthenticationExpired):
                                common.call(60, *command[1:])
                        self.assertEqual([call.args[0] for call in run.call_args_list], [command])
                        sleep.assert_not_called()
        for action in ('stop', 'destroy'):
            with self.subTest(action=action):
                command = ['vastai', action, 'instance', '17']
                if action == 'destroy':
                    command.append('-y')
                with patch.object(common, 'run_timed', side_effect=[
                        cli_response(command, 1, 'stderr', text)]) as run, \
                        patch.object(common.time, 'sleep') as sleep, redirect_stderr(io.StringIO()):
                    with self.assertRaises(common.AuthenticationExpired):
                        common.change_state(17, action)
                self.assertEqual([call.args[0] for call in run.call_args_list], [command])
                sleep.assert_not_called()

    def test_successful_exit_requires_json_for_raw_response(self) -> None:
        for output in ('', 'not json', '{'):
            with self.subTest(output=output), patch.object(common, 'run_timed', return_value=
                    subprocess.CompletedProcess(['vastai'], 0, output, '')):
                with self.assertRaises(common.InvalidResponse):
                    common.call(60, 'search', 'offers', 'rentable=true', '--raw')

    def test_bid_price_is_passed_only_for_interruptible_rental(self) -> None:
        for price in (None, 0.4):
            with self.subTest(price=price), patch.object(common, 'run_timed', return_value=
                    subprocess.CompletedProcess(['vastai'], 0, '{"new_contract": 17}', '')) as run:
                self.assertEqual(common.create('42', 'label', Path('/start'), 'rust:1.98.0-bookworm',
                                               30, bid_price=price), 17)
                command = run.call_args.args[0]
                if price is None:
                    self.assertNotIn('--bid_price', command)
                else:
                    self.assertEqual(command[command.index('--bid_price') + 1], '0.4')

    def test_sparse_search_requires_a_pair_with_values_in_range(self) -> None:
        valid = {'record_one_in': 4, 'cheap_nodes': 4000}
        for nodes, fields in (
            (20_000, {}),
            (20_000, valid),
            (20_000, {'record_one_in': 2, 'cheap_nodes': 1}),
            (2**32 + 1, {'record_one_in': 2**64 - 1, 'cheap_nodes': 2**32 - 1}),
        ):
            with self.subTest(nodes=nodes, fields=fields):
                self.assertEqual(common.sparse_search_settings({'nodes': nodes} | fields), fields)
        for nodes, fields, reason in (
            (20_000, {'record_one_in': 4}, '両方'),
            (20_000, {'cheap_nodes': 4000}, '両方'),
            (20_000, valid | {'record_one_in': 1}, '--record-one-in'),
            (20_000, valid | {'record_one_in': 2**64}, '--record-one-in'),
            (20_000, valid | {'cheap_nodes': 0}, '--cheap-nodes'),
            (20_000, valid | {'cheap_nodes': 20_000}, '--cheap-nodes'),
            (2**32 + 1, valid | {'cheap_nodes': 2**32}, '--cheap-nodes'),
        ):
            with self.subTest(nodes=nodes, fields=fields), self.assertRaisesRegex(common.VastError, reason):
                common.sparse_search_settings({'nodes': nodes} | fields)

    def test_transfer_limit_uses_decimal_megabytes_and_reserves_ten_minutes(self) -> None:
        self.assertEqual(common.transfer_seconds(53_000_000, 3600), 173)
        self.assertEqual(common.transfer_seconds(53_000_000, 700), 100)
        self.assertEqual(common.transfer_seconds(0, 1000), 120)
        self.assertEqual(common.transfer_seconds(0, 600.25), 0.25)
        for remaining, expected in ((18_000, 14_720), (12_600, 12_000)):
            with self.subTest(remaining=remaining):
                self.assertEqual(common.transfer_seconds(7_300_000_000, remaining, min_bytes_per_second=500_000),
                                 expected)
        for remaining in (600, 599, -1):
            with self.subTest(remaining=remaining), self.assertRaises(common.VastError):
                common.transfer_seconds(1, remaining)
        for size in (-1, True, 1.5):
            with self.subTest(size=size), self.assertRaises(common.VastError):
                common.transfer_seconds(size, 1000)

    def test_inspection_validates_every_header_and_summary_field(self) -> None:
        expected = {'generation_commit': 'a' * 40, 'network_checksum': '12' * 32,
                    'rule_set': 'lion-counter:protected+promotion:standard+repetition:fourfold-draw+exhaustion:standard', 'seed': 9700100000, 'teacher_search_budget': 20000}
        settings = {'games': 10, 'nodes': 20000, 'max_ply': 4000, 'hash_mb': 16, 'random_moves': 0}
        header = expected | {'game_count': 9, 'eligible_positions': 120}
        summary = {'games_completed': 10, 'nodes': 20000, 'max_ply': 4000, 'hash_mb': 16,
                   'random_moves_max': 0, 'games_discarded_max_ply': 1, 'recorded_positions': 120}
        def lines(values: dict) -> str:
            return ''.join(f'{key}: {value}\n' for key, value in values.items())
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            log = root / 'book-1.log'
            binary = root / 'minase'
            book = root / 'book-1.mnsd'
            binary.write_text(f'#!{sys.executable}\nimport os, sys\n'
                              f'print({lines(header)!r}, end="")\n'
                              'print(f"priority: {os.getpriority(os.PRIO_PROCESS, 0)}")\n'
                              'print(f"args: {sys.argv[1:]!r}")\n')
            binary.chmod(0o755)
            log.write_text(lines(summary | {'nodes': 1}) + lines(summary))
            outputs = []

            def run_inspection(command, **kwargs):
                result = REAL_RUN(command, check=True, timeout=5, **kwargs)
                outputs.append(common.output_fields(result.stdout))
                return result

            self.assertEqual(common.inspect_teacher(binary, book, log, expected, settings, run_inspection), (9, 120))
            self.assertEqual([row['args'] for row in outputs], [repr(['data', 'selfplay', 'inspect', str(book)])])
            self.assertEqual([row['priority'] for row in outputs], ['19'])

            cases = []
            cases += [('header', key) for key in header]
            cases += [('log', key) for key in summary]
            cases += [('negative', key) for key in ('game_count', 'discarded', 'eligible_positions')]
            for location, key in cases:
                with self.subTest(location=location, key=key):
                    actual, reported = header.copy(), summary.copy()
                    if location == 'header':
                        actual[key] = -1 if key in ('game_count', 'eligible_positions') else '違う値'
                    if location == 'log':
                        reported[key] -= 1
                    if location == 'negative':
                        if key == 'game_count':
                            actual['game_count'], reported['games_discarded_max_ply'] = -1, 11
                        elif key == 'discarded':
                            actual['game_count'], reported['games_discarded_max_ply'] = 11, -1
                        else:
                            actual['eligible_positions'] = reported['recorded_positions'] = -1
                    log.write_text(lines(summary | {'nodes': 1}) + lines(reported))

                    def run(command: list, **kwargs: object) -> subprocess.CompletedProcess:
                        return subprocess.CompletedProcess(command, 0, lines(actual))

                    with self.assertRaises(common.VastError):
                        common.inspect_teacher(binary, book, log, expected, settings, run)


if __name__ == '__main__':
    unittest.main()
