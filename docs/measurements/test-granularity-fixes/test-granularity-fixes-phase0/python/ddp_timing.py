#!/usr/bin/env python3
"""Run the named DDP test three times; timestamp child output as the parent reads it."""
from contextlib import contextmanager
import fcntl
import os
from pathlib import Path
import shutil
import subprocess
import sys
import threading
import time
import unittest
from unittest.mock import patch

from run import ENV, HERE, NICE, ZERO

TEST = 'tests.test_fabric.FabricSettingsTests.test_ddp_keeps_bucket_order_and_broadcasts_rank_zero_buffers'


def children(pid):
    return Path(f'/proc/{pid}/task/{pid}/children').read_text().split()


@contextmanager
def observe(log):
    started = time.monotonic()
    lock = threading.Lock()
    done = threading.Event()
    ranks = set()
    launches = {}

    def emit(text):
        with lock:
            print(f'{time.monotonic() - started:8.3f}s {text}', file=log, flush=True)

    def watch():
        seen = set()
        while not done.is_set():
            stack = list(launches.copy())
            while stack:
                pid = stack.pop()
                try:
                    args = Path(f'/proc/{pid}/cmdline').read_bytes().split(b'\0')[:-1]
                    stack.extend(map(int, children(pid)))
                    stat = Path(f'/proc/{pid}/stat').read_text().rsplit(')', 1)[1].split()
                    if args and (pid, tuple(args)) not in seen:
                        seen.add((pid, tuple(args)))
                        emit(f'process appeared pid={pid} argv={os.fsdecode(b" ".join(args))}')
                    module = args[args.index(b'-m') + 1:][:1] if b'-m' in args else []
                    if module == [b'tests.fabric_cleanup_worker']:
                        ranks.add(pid)
                        emit(f'rank pid={pid} state={stat[0]} cpu_ticks={int(stat[11]) + int(stat[12])}')
                except (ProcessLookupError, FileNotFoundError):
                    continue
            # Observer only: this sampling sleep is not a test condition.
            done.wait(1)

    real_communicate = subprocess.Popen.communicate
    real_read = os.read

    def timed_communicate(process, *args, **kwargs):
        launches[process.pid] = None
        emit(f'communicate pid={process.pid}, timeout={kwargs.get("timeout")}, argv={process.args!r}')
        names = {process.stdout.fileno(): 'stdout', process.stderr.fileno(): 'stderr'}

        def read(fd, size):
            chunk = real_read(fd, size)
            if fd in names:
                for line in chunk.decode(errors='replace').splitlines():
                    emit(f'{names[fd]}: {line}')
                if not chunk:
                    emit(f'{names[fd]} EOF')
            return chunk

        try:
            with patch.object(os, 'read', read):
                return real_communicate(process, *args, **kwargs)
        finally:
            emit(f'communicate left pid={process.pid}, returncode={process.returncode}')

    worker = threading.Thread(target=watch)
    worker.start()
    try:
        with patch.object(subprocess.Popen, 'communicate', timed_communicate):
            yield
    finally:
        done.set()
        worker.join()
        emit(f'observer done, rank pids={sorted(ranks)}')


def one(timeline):
    sys.path.insert(0, str(ZERO))
    with open(timeline, 'w') as log, observe(log):
        result = unittest.main(module=None, argv=['unittest', '-v', TEST], exit=False).result
    return 0 if result.wasSuccessful() and result.testsRun == 1 else 1


def main():
    logs = HERE / 'logs'
    logs.mkdir(exist_ok=True)
    with (HERE / '.lock').open('a') as lock:
        fcntl.flock(lock, fcntl.LOCK_EX)
        for n in (1, 2, 3):
            env = ENV.copy()
            if n == 3:
                env.update(TORCH_CPP_LOG_LEVEL='INFO', TORCH_DISTRIBUTED_DEBUG='INFO')
            command = [*NICE, str(ZERO / '.venv/bin/python'), str(Path(__file__).resolve()),
                       str(logs / f'ddp-{n}.timeline.log')]
            with (logs / f'ddp-{n}.log').open('w') as log:
                print('command:', *command, file=log, flush=True)
                print(f'DDP logging: {env.get("TORCH_DISTRIBUTED_DEBUG")}', file=log, flush=True)
                print(f'loadavg: {os.getloadavg()}; affinity CPUs: {len(os.sched_getaffinity(0))}; '
                      f'py-spy: {shutil.which("py-spy")}', file=log, flush=True)
                started = time.monotonic()
                result = subprocess.run(command, cwd=ZERO, env=env, stdout=log, stderr=subprocess.STDOUT)
                line = f'ddp-{n}: exit={result.returncode} wall={time.monotonic() - started:.3f}s'
                print(line, file=log, flush=True)
                print(line, flush=True)


if __name__ == '__main__':
    if len(sys.argv) == 2:
        raise SystemExit(one(sys.argv[1]))
    main()
