"""Unit tests for UsiProcess and GameWorkerRunner fault handling using lightweight Python fake child processes (no real engine, no net, no TT)."""

from __future__ import annotations

import queue
import sys
import tempfile
import threading
import time
import unittest
from pathlib import Path

from lishogi_bot.config import parse_config_toml
from lishogi_bot.coordinator import WorkerLaunchMode, WorkerOutcome
from lishogi_bot.runner import run_game_worker
from lishogi_bot.session import PostKind, PostStatus
from lishogi_bot.types import AccountInfo
from lishogi_bot.usi_process import UsiEvent, UsiLineEvent, UsiProcess, UsiTerminatedEvent
from tests.unit.test_config import VALID_TOML


def write_fake_engine(tmp_dir: Path, body: str) -> Path:
    script = tmp_dir / "fake_engine.py"
    script.write_text(f"#!{sys.executable}\nimport sys, time, signal\n{body}\n", encoding="utf-8")
    script.chmod(0o755)
    return script


class TestDriverFaults(unittest.TestCase):
    def test_usi_process_tags_search_id_detects_eof_and_force_kills_unresponsive_child(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            # 1. Fake engine that answers usiok/readyok, echoes search line, then exits unexpectedly (EOF):
            eof_engine = write_fake_engine(
                Path(tmp),
                """
for line in sys.stdin:
    cmd = line.strip()
    if cmd == "usi":
        print("usiok", flush=True)
    elif cmd == "isready":
        print("readyok", flush=True)
    elif cmd.startswith("go"):
        print("info depth 1 score cp 12 pv 8i8h", flush=True)
        sys.exit(1)
""",
            )
            q: queue.Queue[UsiEvent] = queue.Queue()
            proc = UsiProcess(str(eof_engine), q.put)
            try:
                proc.send_line("usi")
                ev1 = q.get(timeout=3.0)
                self.assertIsInstance(ev1, UsiLineEvent)
                assert isinstance(ev1, UsiLineEvent)
                self.assertEqual(ev1.line, "usiok")
                proc.send_line("go movetime 1000", search_id=7)
                seen_info = False
                seen_term = False
                for _ in range(4):
                    ev = q.get(timeout=3.0)
                    if isinstance(ev, UsiLineEvent) and ev.line.startswith("info depth 1"):
                        self.assertEqual(ev.search_id, 7)
                        seen_info = True
                    elif isinstance(ev, UsiTerminatedEvent):
                        self.assertEqual(ev.returncode, 1)
                        seen_term = True
                        break
                self.assertTrue(seen_info)
                self.assertTrue(seen_term)
            finally:
                proc.close(force=True)

            # 2. Unresponsive child that traps SIGTERM and ignores stdin/quit -> close(force=False, quit_timeout_seconds=0.1) MUST SIGKILL and wait() reap!
            hung_engine = write_fake_engine(
                Path(tmp),
                """
signal.signal(signal.SIGTERM, signal.SIG_IGN)
print("usiok", flush=True)
while True:
    time.sleep(10)
""",
            )
            q2: queue.Queue[UsiEvent] = queue.Queue()
            proc2 = UsiProcess(str(hung_engine), q2.put)
            self.assertIsInstance(q2.get(timeout=3.0), UsiLineEvent)
            rc = proc2.close(force=False, quit_timeout_seconds=0.1)
            self.assertIsNotNone(rc)
            self.assertIsNotNone(proc2.poll())
            # Drain any single termination event emitted before close returned, then ensure no late events arrive after close:
            while not q2.empty():
                q2.get_nowait()
            # 3. Child that closes stdout WITHOUT exiting -> unexpected EOF MUST immediately force-kill, reap, and emit UsiTerminatedEvent!
            close_stdout_engine = write_fake_engine(
                Path(tmp),
                """
import os
print("usiok", flush=True)
os.close(1)
while True:
    time.sleep(10)
""",
            )
            q3: queue.Queue[UsiEvent] = queue.Queue()
            proc3 = UsiProcess(str(close_stdout_engine), q3.put)
            try:
                self.assertIsInstance(q3.get(timeout=3.0), UsiLineEvent)
                ev_eof = q3.get(timeout=1.5)
                self.assertIsInstance(ev_eof, UsiTerminatedEvent)
                self.assertIsNotNone(proc3.poll())
            finally:
                proc3.close(force=True)

    def test_runner_fires_watchdog_even_while_http_post_blocks_and_handles_info_string_error(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            tmp_path = Path(tmp)
            # Fake engine that hangs after "go" without outputting bestmove, while chat POST blocks!
            hang_on_go = write_fake_engine(
                tmp_path,
                """
for line in sys.stdin:
    cmd = line.strip()
    if cmd == "usi":
        print("usiok", flush=True)
    elif cmd == "isready":
        print("info string network_sha256 " + "b" * 64, flush=True)
        print("readyok", flush=True)
    elif cmd.startswith("go"):
        while True:
            time.sleep(10)
""",
            )
            cfg_base = parse_config_toml(VALID_TOML)
            cfg = parse_config_toml(
                VALID_TOML.replace('/opt/minase/minase', str(hang_on_go)).replace(
                    "first_move_ms = 1000", "first_move_ms = 20"
                )
            )
            del cfg_base

            post_started = threading.Event()
            unblock_post = threading.Event()
            worker_returned_while_post_blocked = False

            class BlockingFakeHttp:
                def iter_ndjson_stream(self, path: str, *, stop_event=None, on_connected=None):
                    del path
                    if on_connected:
                        on_connected()
                    yield {
                        "type": "gameFull",
                        "id": "g_hang",
                        "variant": {"key": "chushogi"},
                        "clock": {"initial": 600000, "increment": 0, "byoyomi": 30000, "periods": 1},
                        "speed": "rapid",
                        "rated": False,
                        "sente": {"id": "minase-bot", "name": "minase-bot"},
                        "gote": {"id": "opp", "name": "opp"},
                        "initialSfen": "startpos",
                        "state": {
                            "type": "gameState",
                            "moves": "",
                            "btime": 600000,
                            "wtime": 600000,
                            "binc": 0,
                            "winc": 0,
                            "byo": 30000,
                            "status": "started",
                        },
                    }
                    while stop_event is not None and not stop_event.is_set():
                        stop_event.wait(0.05)

                def post_game_action(self, game_id: str, kind: PostKind, *, move=None, chat_text=None):
                    del game_id, move, chat_text
                    if kind is PostKind.CHAT:
                        post_started.set()
                        # Block far longer than the 80 ms search watchdog unless explicitly unblocked AFTER worker exits!
                        unblock_post.wait(timeout=5.0)
                    return PostStatus.OK, None

            t_start = time.monotonic()
            try:
                outcome = run_game_worker(
                    config=cfg,
                    bot_account=AccountInfo("minase-bot", "minase-bot"),
                    game_id="g_hang",
                    launch_mode=WorkerLaunchMode.INITIAL,
                    http_client=BlockingFakeHttp(),  # type: ignore[arg-type]
                    log_dir=tmp_path / "logs",
                    search_watchdog_grace_ms=60,
                )
                worker_returned_while_post_blocked = post_started.is_set() and not unblock_post.is_set()
                elapsed_s = time.monotonic() - t_start
                self.assertEqual(outcome, WorkerOutcome.WORKER_FAULT)
                self.assertTrue(worker_returned_while_post_blocked)
                self.assertLess(elapsed_s, 1.5)
                self.assertTrue((tmp_path / "logs" / "games" / "g_hang.log").is_file())
            finally:
                unblock_post.set()

            # Also verify info string error: emitted by child triggers immediate WORKER_FAULT and reaps child:
            err_engine = write_fake_engine(
                tmp_path,
                """
for line in sys.stdin:
    cmd = line.strip()
    if cmd == "usi":
        print("usiok", flush=True)
    elif cmd == "isready":
        print("info string error: failed to load evaluation file", flush=True)
        while True:
            time.sleep(10)
""",
            )
            cfg_err = parse_config_toml(VALID_TOML.replace('/opt/minase/minase', str(err_engine)))

            class QuickFakeHttp:
                def iter_ndjson_stream(self, path: str, *, stop_event=None, on_connected=None):
                    del path
                    if on_connected:
                        on_connected()
                    yield {
                        "type": "gameFull",
                        "id": "g_err",
                        "variant": {"key": "chushogi"},
                        "clock": {"initial": 600000, "increment": 0, "byoyomi": 30000, "periods": 1},
                        "speed": "rapid",
                        "rated": False,
                        "sente": {"id": "minase-bot", "name": "minase-bot"},
                        "gote": {"id": "opp", "name": "opp"},
                        "initialSfen": "startpos",
                        "state": {
                            "type": "gameState",
                            "moves": "",
                            "btime": 600000,
                            "wtime": 600000,
                            "binc": 0,
                            "winc": 0,
                            "byo": 30000,
                            "status": "started",
                        },
                    }
                    while stop_event is not None and not stop_event.is_set():
                        stop_event.wait(0.05)

                def post_game_action(self, game_id: str, kind: PostKind, *, move=None, chat_text=None):
                    del game_id, kind, move, chat_text
                    return PostStatus.OK, None

            outcome_err = run_game_worker(
                config=cfg_err,
                bot_account=AccountInfo("minase-bot", "minase-bot"),
                game_id="g_err",
                launch_mode=WorkerLaunchMode.INITIAL,
                http_client=QuickFakeHttp(),  # type: ignore[arg-type]
                log_dir=tmp_path / "logs",
            )
            self.assertEqual(outcome_err, WorkerOutcome.WORKER_FAULT)
            self.assertTrue((tmp_path / "logs" / "games" / "g_err.log").is_file())


if __name__ == "__main__":
    unittest.main()
