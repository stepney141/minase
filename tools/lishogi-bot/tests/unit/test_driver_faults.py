"""Unit tests for UsiProcess and GameWorkerRunner fault handling using lightweight Python fake child processes (no real engine, no net, no TT)."""

from __future__ import annotations

import io
import os
import queue
import signal
import sys
import tempfile
import threading
import unittest
from contextlib import redirect_stderr, suppress
from pathlib import Path

from lishogi_bot.__main__ import main as cli_main
from lishogi_bot.config import parse_config_toml
from lishogi_bot.coordinator import WorkerLaunchMode, WorkerOutcome
from lishogi_bot.runner import run_game_worker, run_self_check
from lishogi_bot.session import PostKind, PostStatus
from lishogi_bot.types import AccountInfo
from lishogi_bot.usi_process import UsiEvent, UsiLineEvent, UsiProcess, UsiTerminatedEvent
from tests.unit.test_config import VALID_TOML


def write_fake_engine(tmp_dir: Path, body: str) -> Path:
    script = tmp_dir / "fake_engine.py"
    script.write_text(f"#!{sys.executable}\nimport sys, signal\n{body}\n", encoding="utf-8")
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
                self.assertEqual(q.get(timeout=3), UsiLineEvent("usiok"))
                proc.send_line("go movetime 1000", search_id=7)
                self.assertEqual(q.get(timeout=3), UsiLineEvent("info depth 1 score cp 12 pv 8i8h", 7))
                self.assertEqual(q.get(timeout=3), UsiTerminatedEvent(1))
            finally:
                proc.close(force=True)

            # 2. Unresponsive child that traps SIGTERM and ignores stdin/quit -> close(force=False, quit_timeout_seconds=0.1) MUST SIGKILL and wait() reap!
            hung_engine = write_fake_engine(
                Path(tmp),
                """
signal.signal(signal.SIGTERM, signal.SIG_IGN)
print("usiok", flush=True)
signal.pause()
""",
            )
            q2: queue.Queue[UsiEvent] = queue.Queue()
            proc2 = UsiProcess(str(hung_engine), q2.put)
            try:
                self.assertEqual(q2.get(timeout=3), UsiLineEvent("usiok"))
                self.assertEqual(proc2.close(force=False, quit_timeout_seconds=0.1), -signal.SIGKILL)
                self.assertEqual(proc2.poll(), -signal.SIGKILL)
                with self.assertRaises(queue.Empty):
                    q2.get_nowait()
            finally:
                proc2.close(force=True)
            # 3. Child that closes stdout WITHOUT exiting -> unexpected EOF MUST immediately force-kill, reap, and emit UsiTerminatedEvent!
            close_stdout_engine = write_fake_engine(
                Path(tmp),
                """
import os
print("usiok", flush=True)
os.close(1)
signal.pause()
""",
            )
            q3: queue.Queue[UsiEvent] = queue.Queue()
            proc3 = UsiProcess(str(close_stdout_engine), q3.put)
            try:
                self.assertEqual(q3.get(timeout=3), UsiLineEvent("usiok"))
                self.assertEqual(q3.get(timeout=3), UsiTerminatedEvent(-signal.SIGKILL))
                self.assertEqual(proc3.poll(), -signal.SIGKILL)
            finally:
                proc3.close(force=True)

    def test_runner_fires_watchdog_while_http_post_is_blocked(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            tmp_path = Path(tmp)
            ready_gate = tmp_path / "ready_gate"
            os.mkfifo(ready_gate)
            # The parent opens both ends so it can release the handshake after notification
            # without having to wait for the child to open the FIFO.
            gate_fd = os.open(ready_gate, os.O_RDWR)
            self.addCleanup(os.close, gate_fd)
            hang_on_go = write_fake_engine(
                tmp_path,
                f"""
for line in sys.stdin:
    cmd = line.strip()
    if cmd == "usi":
        print("usiok", flush=True)
    elif cmd == "isready":
        with open({str(ready_gate)!r}, "rb", buffering=0) as gate:
            gate.read(1)
        print("info string network_sha256 " + "b" * 64, flush=True)
        print("readyok", flush=True)
    elif cmd.startswith("go"):
        print("info string received go", flush=True)
    elif cmd == "stop":
        print("bestmove resign", flush=True)
    elif cmd == "quit":
        break
""",
            )
            cfg = parse_config_toml(
                VALID_TOML.replace('/opt/minase/minase', str(hang_on_go)).replace(
                    "first_move_ms = 1000", "first_move_ms = 20"
                )
            )

            post_started = threading.Event()
            unblock_post = threading.Event()
            post_returned = threading.Event()
            outcomes: queue.Queue[WorkerOutcome] = queue.Queue()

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
                    unblock_post.wait()
                    yield {"type": "gameState", "moves": "", "status": "aborted",
                           "btime": 600000, "wtime": 600000, "binc": 0, "winc": 0, "byo": 30000}

                def post_game_action(self, game_id: str, kind: PostKind, *, move=None, chat_text=None):
                    del game_id, move, chat_text
                    if kind is PostKind.CHAT:
                        post_started.set()
                        unblock_post.wait()
                        post_returned.set()
                    return PostStatus.OK, None

            def run():
                outcomes.put(run_game_worker(
                    config=cfg,
                    bot_account=AccountInfo("minase-bot", "minase-bot"),
                    game_id="g_hang",
                    launch_mode=WorkerLaunchMode.INITIAL,
                    http_client=BlockingFakeHttp(),  # type: ignore[arg-type]
                    log_dir=tmp_path / "logs",
                    search_watchdog_grace_ms=1000,
                ))

            worker = threading.Thread(target=run, daemon=True)
            worker.start()
            try:
                started = post_started.wait(timeout=5)
                os.write(gate_fd, b"x")
                self.assertTrue(started, "chat POST never started")
                try:
                    outcome = outcomes.get(timeout=5)
                except queue.Empty:
                    self.fail("worker did not finish while chat POST was blocked")
                self.assertEqual(outcome, WorkerOutcome.WORKER_FAULT)
                self.assertFalse(post_returned.is_set())
                log = (tmp_path / "logs" / "games" / "g_hang.log").read_text()
                self.assertIn("USI < info string received go", log)
                self.assertIn("reason=Engine watchdog expired: search_watchdog", log)
            finally:
                unblock_post.set()
                worker.join(timeout=5)

    def test_runner_reports_engine_error_instead_of_handshake_timeout(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            tmp_path = Path(tmp)
            pid_file = tmp_path / "engine.pid"
            err_engine = write_fake_engine(
                tmp_path,
                f"""
import os
from pathlib import Path

for line in sys.stdin:
    cmd = line.strip()
    if cmd == "usi":
        print("usiok", flush=True)
    elif cmd == "isready":
        Path({str(pid_file)!r}).write_text(str(os.getpid()))
        print("info string error: failed to load evaluation file", flush=True)
        print("info string network_sha256 " + "b" * 64, flush=True)
        print("readyok", flush=True)
    elif cmd.startswith("go"):
        sys.exit(1)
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
            pid = int(pid_file.read_text())
            try:
                exited_pid, _ = os.waitpid(pid, os.WNOHANG)
            except ChildProcessError:
                already_reaped = True
            else:
                already_reaped = False
                if exited_pid == 0:
                    os.kill(pid, signal.SIGKILL)
                    with suppress(ChildProcessError):
                        os.waitpid(pid, 0)
            self.assertTrue(already_reaped, "the worker returned before reaping the failed engine")
            self.assertEqual(outcome_err, WorkerOutcome.WORKER_FAULT)
            log = (tmp_path / "logs" / "games" / "g_err.log").read_text()
            self.assertIn("reason=info string error: failed to load evaluation file", log)


    def test_self_check_rejects_mismatched_network_digest_before_search(self) -> None:
        with tempfile.TemporaryDirectory() as tmp, redirect_stderr(io.StringIO()) as stderr:
            root = Path(tmp)
            engine = write_fake_engine(
                root,
                """
for line in sys.stdin:
    cmd = line.strip()
    if cmd == "usi":
        print("usiok", flush=True)
    elif cmd == "isready":
        print("info string network_sha256 " + "b" * 64, flush=True)
        print("readyok", flush=True)
    elif cmd.startswith("go movetime") or cmd == "stop":
        print("bestmove 8i8h", flush=True)
    elif cmd == "quit":
        break
""",
            )
            config = root / "config.toml"
            config.write_text(VALID_TOML.replace("/opt/minase/minase", str(engine)), encoding="utf-8")
            result = cli_main([
                "--config", str(config), "--log-dir", str(root / "logs"),
                "--self-check", "--expected-net-sha256", "a" * 64,
            ])
            self.assertNotEqual(result, 0)
            self.assertIn("mismatched engine network SHA-256", stderr.getvalue())
            transcript = (root / "logs" / "games" / "self-check.log").read_text(encoding="utf-8")
            self.assertIn("USI < info string network_sha256 " + "b" * 64, transcript)
            self.assertNotIn("USI > usinewgame", transcript)
            self.assertNotIn("USI > go ", transcript)

    def test_self_check_rejects_invalid_expected_digest_before_engine_launch(self) -> None:
        for digest in ("a" * 63, "g" * 64):
            with self.subTest(digest=digest), tempfile.TemporaryDirectory() as tmp, redirect_stderr(io.StringIO()) as stderr:
                root = Path(tmp)
                config = parse_config_toml(VALID_TOML.replace("/opt/minase/minase", str(root / "missing")))
                result = run_self_check(config=config, log_dir=root / "logs", expected_net_sha256=digest)
                self.assertNotEqual(result, 0)
                self.assertIn("64-digit hexadecimal network SHA-256", stderr.getvalue())


if __name__ == "__main__":
    unittest.main()
