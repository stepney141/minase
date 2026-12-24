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

        def receive_move(search_id: int, *, played: tuple[str, ...] | None = None) -> None:
            _, response = wait_for_line(q, lambda line: line.split()[:1] == ["bestmove"])
            self.assertEqual(response.search_id, search_id)
            words = response.line.split()
            self.assertIn(len(words), (2, 4), response.line)
            self.assertEqual(words[2:3], ["ponder"] if len(words) == 4 else [])
            move = words[1]
            moves = () if played is None and words == ["bestmove", "resign"] else tuple(words[1::2])
            self.assertEqual(parse_moves(" ".join(moves)), moves)
            if played is not None:
                # The synchronous ready response follows the position validation.
                proc.send_line("position startpos moves " + " ".join((*played, move)))
                proc.send_line("isready")
                wait_for_line(q, lambda line: line == "readyok")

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
            receive_move(1, played=())

            # 2. Ponder search + ponderhit returns a legal bestmove:
            # 8i8h and 5d5e are standard legal opening pawn moves in chu shogi.
            ponder_position = ("8i8h", "5d5e")
            proc.send_line("position startpos moves " + " ".join(ponder_position))
            proc.send_line("go ponder btime 5000 wtime 5000 byoyomi 150", search_id=2)
            proc.send_line("ponderhit", search_id=2)
            receive_move(2, played=ponder_position)

            # 3. Ponder miss: go ponder -> stop -> discard bestmove -> next normal search succeeds:
            proc.send_line("position startpos moves 8i8h 5d5e 7j6h 2c2b")
            proc.send_line("go ponder btime 5000 wtime 5000 byoyomi 150", search_id=3)
            proc.send_line("stop", search_id=3)
            receive_move(3)

            actual_position = ("8i8h", "5d5e", "7j6h", "8d8e")
            proc.send_line("position startpos moves " + " ".join(actual_position))
            proc.send_line("go movetime 40", search_id=4)
            receive_move(4, played=actual_position)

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
                self.assertIn("Self-check passed", (log_dir / "lishogi-bot.log").read_text(encoding="utf-8"))
                transcript = (log_dir / "games" / "self-check.log").read_text(encoding="utf-8")
                exchanges = [line.split("monotonic_ms=", 1)[1].split(" ", 1)[1]
                             for line in transcript.splitlines() if " USI " in line]
                milestones = [
                    "search_id=None USI > usi",
                    "search_id=None USI < usiok",
                    "search_id=None USI > isready",
                    f"search_id=None USI < info string network_sha256 {expected_sha}",
                    "search_id=None USI < readyok",
                    "search_id=None USI > usinewgame",
                    "search_id=1 USI > go movetime ",
                    "search_id=1 USI < bestmove ",
                    "search_id=2 USI > go ponder ",
                    "search_id=2 USI > stop",
                    "search_id=2 USI < bestmove ",
                ]
                observed = [prefix for event in exchanges for prefix in milestones
                            if (event.startswith(prefix) if prefix.endswith(" ") else event == prefix)]
                self.assertEqual(observed, milestones)
            finally:
                if saved_token is not None:
                    os.environ["LISHOGI_BOT_TOKEN"] = saved_token


if __name__ == "__main__":
    unittest.main()
