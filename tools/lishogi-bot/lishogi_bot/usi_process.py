"""Non-blocking USI child process wrapper with search-ID output tagging and deterministic reaping.

Spawns [engine_path, "--protocol", "usi"] directly with shell=False, isolates stdin writes on a
dedicated writer queue so full pipes never stall watchdog timers, force-kills and reaps children that
close stdout without exiting, and guarantees quit -> wait -> SIGKILL -> wait cleanup on close.
"""

from __future__ import annotations

import queue
import subprocess
import threading
from collections.abc import Callable
from dataclasses import dataclass


@dataclass(frozen=True)
class UsiLineEvent:
    line: str
    search_id: int | None = None


@dataclass(frozen=True)
class UsiTerminatedEvent:
    returncode: int | None


UsiEvent = UsiLineEvent | UsiTerminatedEvent


class UsiProcess:
    def __init__(self, engine_path: str, on_event: Callable[[UsiEvent], None]) -> None:
        self._process = subprocess.Popen(
            [engine_path, "--protocol", "usi"], shell=False,
            stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.DEVNULL,
            text=True, encoding="utf-8", bufsize=1,
        )
        self._search_id: int | None = None
        self._closed = threading.Event()
        self._write_queue: queue.Queue[str | None] = queue.Queue()
        self._writer = threading.Thread(target=self._write, daemon=True)
        self._reader = threading.Thread(target=self._read, args=(on_event,), daemon=True)
        self._writer.start()
        self._reader.start()

    def _write(self) -> None:
        assert self._process.stdin is not None
        try:
            while True:
                item = self._write_queue.get()
                if item is None:
                    break
                self._process.stdin.write(item)
                self._process.stdin.flush()
        except OSError:
            pass

    def _read(self, on_event: Callable[[UsiEvent], None]) -> None:
        assert self._process.stdout is not None
        try:
            for line in self._process.stdout:
                if self._closed.is_set():
                    break
                on_event(UsiLineEvent(line.rstrip("\r\n"), self._search_id))
        except (OSError, UnicodeError):
            self._process.kill()
        finally:
            try:
                self._process.stdout.close()
            except OSError:
                pass
            if not self._closed.is_set():
                # Unexpected stdout EOF while session still owns the child: reap or force-kill immediately.
                try:
                    rc = self._process.wait(timeout=0.1)
                except subprocess.TimeoutExpired:
                    self._process.kill()
                    rc = self._process.wait()
                if not self._closed.is_set():
                    on_event(UsiTerminatedEvent(rc))

    def send_line(self, line: str, *, search_id: int | None = None) -> None:
        if search_id is not None:
            self._search_id = search_id
        if not self._closed.is_set():
            self._write_queue.put(line + "\n")

    def poll(self) -> int | None:
        return self._process.poll()

    def close(self, *, force: bool, quit_timeout_seconds: float = 5.0) -> int | None:
        self._closed.set()
        process = self._process
        if process.poll() is None and not force:
            self._write_queue.put("quit\n")
            self._write_queue.put(None)
            try:
                process.wait(timeout=quit_timeout_seconds)
            except subprocess.TimeoutExpired:
                pass
        else:
            self._write_queue.put(None)
        if process.poll() is None:
            process.kill()
        returncode = process.wait()
        try:
            if process.stdin is not None:
                process.stdin.close()
        except OSError:
            pass
        if threading.current_thread() is not self._reader:
            self._reader.join(timeout=1.0)
        if threading.current_thread() is not self._writer:
            self._writer.join(timeout=1.0)
        return returncode
