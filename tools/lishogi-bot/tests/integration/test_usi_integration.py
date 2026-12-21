"""Integration tests driving the real minase binary with test-layer-stack.bin through UsiProcess and --self-check."""

from __future__ import annotations

import hashlib
import os
import queue
import tempfile
import time
import unittest
from pathlib import Path

from lishogi_bot.__main__ import main as cli_main
from lishogi_bot.types import parse_moves
from lishogi_bot.usi_process import UsiEvent, UsiLineEvent, UsiProcess, UsiTerminatedEvent


def require_env_path(var_name: str) -> Path:
    if var_name not in os.environ or not os.environ[var_name]:
        raise RuntimeError(f"Required environment variable {var_name} is not set")
    val = os.environ[var_name]
    path = Path(val)
    if not path.is_file():
        raise RuntimeError(f"{var_name} does not point to an existing file: {path}")
    return path


def wait_for_line(
    q: queue.Queue[UsiEvent],
    predicate,
    *,
    timeout: float = 15.0,
) -> tuple[list[UsiLineEvent], UsiLineEvent]:
    collected: list[UsiLineEvent] = []
    deadline = time.monotonic() + timeout
    while True:
        remaining = deadline - time.monotonic()
        if remaining <= 0:
            raise TimeoutError(f"Timed out after {timeout}s waiting for expected USI line: {collected}")
        try:
            ev = q.get(timeout=remaining)
        except queue.Empty as exc:
            raise TimeoutError(f"Timed out after {timeout}s waiting for expected USI line: {collected}") from exc
        if isinstance(ev, UsiTerminatedEvent):
            raise AssertionError(f"minase terminated unexpectedly with code {ev.returncode}: {collected}")
        assert isinstance(ev, UsiLineEvent)
        if ev.line.startswith("info string error:"):
            raise AssertionError(f"minase reported USI error: {ev.line}")
        collected.append(ev)
        if predicate(ev.line):
            return collected, ev


class TestUsiIntegration(unittest.TestCase):
    def test_real_minase_handshake_normal_search_ponderhit_ponder_stop_and_quit(self) -> None:
        minase_bin = require_env_path("MINASE_BIN")
        test_net = require_env_path("MINASE_TEST_NET")
        expected_sha = hashlib.sha256(test_net.read_bytes()).hexdigest()

        q: queue.Queue[UsiEvent] = queue.Queue()
        proc = UsiProcess(str(minase_bin), q.put)
        try:
            proc.send_line("usi")
            wait_for_line(q, lambda line: line == "usiok")

            for opt in (
                "setoption name RuleSet value lishogi",
                f"setoption name EvalFile value {test_net}",
                "setoption name USI_Variant value chushogi",
                "setoption name Threads value 1",
                "setoption name USI_Hash value 1",
                "setoption name ByoyomiMargin value 30",
                "setoption name DrawValueBlack value -1",
                "setoption name DrawValueWhite value -1",
                "isready",
            ):
                proc.send_line(opt)

            ready_lines, _ = wait_for_line(q, lambda line: line == "readyok")
            self.assertTrue(
                any(ev.line == f"info string network_sha256 {expected_sha}" for ev in ready_lines),
                f"missing network_sha256 {expected_sha} in {[e.line for e in ready_lines]}",
            )

            proc.send_line("usinewgame")

            # 1. Normal search returns a syntactically valid and engine-accepted legal chu-shogi bestmove:
            proc.send_line("position startpos")
            proc.send_line("go movetime 40", search_id=1)
            _, bm1 = wait_for_line(q, lambda line: line.startswith("bestmove "))
            self.assertEqual(bm1.search_id, 1)
            first_move = bm1.line.split()[1]
            self.assertEqual(parse_moves(first_move), (first_move,))
            # Verify real minase accepts first_move as a legal move on startpos without info string error:
            proc.send_line(f"position startpos moves {first_move}")
            proc.send_line("isready")
            wait_for_line(q, lambda line: line == "readyok")

            # 2. Ponder search + ponderhit returns a legal bestmove:
            # 8i8h and 5d5e are standard legal opening pawn moves in chu shogi.
            proc.send_line("position startpos moves 8i8h 5d5e")
            proc.send_line("go ponder btime 5000 wtime 5000 byoyomi 150", search_id=2)
            proc.send_line("ponderhit", search_id=2)
            _, bm2 = wait_for_line(q, lambda line: line.startswith("bestmove "))
            self.assertEqual(bm2.search_id, 2)
            second_move = bm2.line.split()[1]
            self.assertEqual(parse_moves(second_move), (second_move,))

            # 3. Ponder miss: go ponder -> stop -> discard bestmove -> next normal search succeeds:
            proc.send_line("position startpos moves 8i8h 5d5e 7j6h 2c2b")
            proc.send_line("go ponder btime 5000 wtime 5000 byoyomi 150", search_id=3)
            proc.send_line("stop", search_id=3)
            _, bm3 = wait_for_line(q, lambda line: line.startswith("bestmove "))
            self.assertEqual(bm3.search_id, 3)

            proc.send_line("position startpos moves 8i8h 5d5e 7j6h 8d8e")
            proc.send_line("go movetime 40", search_id=4)
            _, bm4 = wait_for_line(q, lambda line: line.startswith("bestmove "))
            self.assertEqual(bm4.search_id, 4)

            rc = proc.close(force=False, quit_timeout_seconds=5.0)
            self.assertEqual(rc, 0)
        finally:
            proc.close(force=True)

    def test_cli_self_check_succeeds_without_bot_token(self) -> None:
        minase_bin = require_env_path("MINASE_BIN")
        test_net = require_env_path("MINASE_TEST_NET")
        expected_sha = hashlib.sha256(test_net.read_bytes()).hexdigest()

        with tempfile.TemporaryDirectory() as tmp:
            tmp_path = Path(tmp)
            cfg_path = tmp_path / "config.toml"
            log_dir = tmp_path / "logs"
            from tests.unit.test_config import VALID_TOML

            cfg_text = (
                VALID_TOML.replace("/opt/minase/minase", str(minase_bin))
                .replace("/opt/minase/eval.nnue", str(test_net))
                .replace("threads = 6", "threads = 1")
                .replace("usi_hash_mib = 2048", "usi_hash_mib = 1")
            )
            cfg_path.write_text(cfg_text, encoding="utf-8")

            saved_token = os.environ.pop("LISHOGI_BOT_TOKEN", None)
            try:
                rc = cli_main(
                    [
                        "--config",
                        str(cfg_path),
                        "--log-dir",
                        str(log_dir),
                        "--self-check",
                        "--expected-net-sha256",
                        expected_sha,
                    ]
                )
                self.assertEqual(rc, 0)

                # Wrong expected SHA-256 MUST fail self-check with non-zero exit code:
                rc_bad = cli_main(
                    [
                        "--config",
                        str(cfg_path),
                        "--log-dir",
                        str(log_dir),
                        "--self-check",
                        "--expected-net-sha256",
                        "0" * 64,
                    ]
                )
                self.assertNotEqual(rc_bad, 0)
            finally:
                if saved_token is not None:
                    os.environ["LISHOGI_BOT_TOKEN"] = saved_token


if __name__ == "__main__":
    unittest.main()
