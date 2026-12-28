#!/usr/bin/env python3
"""Exercise protocol decisions and subprocess handling without the engine."""

import contextlib
import io
import sys
import textwrap
import unittest
from pathlib import Path

import smoke_test

VERSION = "3.9.0"
NET = Path("test net.bin")
USI = {
    "usi": ["id name minase 3.9.0", "usiok"],
    "setoption name RuleSet value JCSA": [],
    "setoption name EvalFile value test net.bin": [],
    "setoption name USI_Hash value 1": [],
    "isready": ["readyok"],
    "usinewgame": [], "position startpos": [],
    "go depth 1": ["bestmove a1a2"], "quit": [],
}
CECP = {
    "xboard": [], "protover 2": ['feature myname="minase 3.9.0"', "feature done=1"],
    "variant chu": [], "option RuleSet=JCSA": [], "option EvalFile=test net.bin": [],
    "memory 1": [], "new": [], "sd 1": [],
    "go": ["move a1a2,", "move a2a3"], "ping 1": ["pong 1"], "quit": [],
}


class ResponseTests(unittest.TestCase):
    def test_identity_must_match_version_exactly(self):
        smoke_test.check_identity("minase 3.9.0", VERSION)
        for name in ("minase 3.8.0", "minase 3.9.0-rc.1", "other 3.9.0"):
            with self.assertRaisesRegex(ValueError, "expected engine name"):
                smoke_test.check_identity(name, VERSION)

    def test_engine_error_prefixes(self):
        for line in ("info string error: missing network", "Error (EvalFile)", "Illegal move", "tellusererror failure"):
            self.assertTrue(smoke_test.engine_error(line), line)
        self.assertFalse(smoke_test.engine_error("info string no error: ready"))

    def test_bestmove_requires_non_resigning_move(self):
        smoke_test.check_bestmove("bestmove a1a2 ponder a3a4")
        for line in ("bestmove", "bestmove resign"):
            with self.assertRaisesRegex(ValueError, "non-resigning bestmove"):
                smoke_test.check_bestmove(line)


class ProgressTests(unittest.TestCase):
    def run_fake(self, script, protocol="usi", timeout=3):
        output = io.StringIO()
        with contextlib.redirect_stdout(output):
            smoke_test.run_protocol([sys.executable, "-c", textwrap.dedent(script)], protocol, NET, VERSION, timeout)
        return output.getvalue().splitlines()

    def transcript(self, commands, protocol="usi", status=0, timeout=3):
        return self.run_fake(f"""
            import sys
            if sys.argv[1:] != ['--protocol', {protocol!r}]:
                raise SystemExit(3)
            for command, replies in {list(commands.items())!r}:
                if sys.stdin.readline().rstrip('\\n') != command:
                    raise SystemExit(4)
                for reply in replies:
                    print(reply, flush=True)
            raise SystemExit({status})
        """, protocol, timeout)

    def test_usi_reaches_search_and_quits(self):
        self.assertIn("bestmove a1a2", self.transcript(USI))

    def test_cecp_waits_for_pong_after_both_move_lines(self):
        output = self.transcript(CECP, "cecp")
        self.assertEqual(output[-3:], ["move a1a2,", "move a2a3", "pong 1"])

    def test_cecp_rejects_pong_without_move(self):
        with self.assertRaisesRegex(ValueError, "without a move"):
            self.transcript(dict(CECP, go=[]), "cecp")

    def test_cecp_does_not_accept_moves_without_pong(self):
        with self.assertRaisesRegex(ValueError, "waiting for move and pong 1: timed out"):
            self.run_fake(f"""
                import sys
                for command, replies in {list(dict(CECP, **{'ping 1': []}).items())[:-1]!r}:
                    if sys.stdin.readline().rstrip('\\n') != command:
                        raise SystemExit(4)
                    for reply in replies:
                        print(reply, flush=True)
                sys.stdin.read()
            """, "cecp", timeout=2)

    def test_missing_reply_times_out(self):
        with self.assertRaisesRegex(ValueError, "waiting for id name and usiok: timed out"):
            self.run_fake("import sys; sys.stdin.read()", timeout=0.5)

    def test_early_output_close_is_not_clean_exit(self):
        with self.assertRaisesRegex(ValueError, "waiting for id name and usiok: engine output closed"):
            self.run_fake("import sys; sys.stdin.readline(); print('id name minase 3.9.0')")

    def test_stderr_handshake_is_not_a_protocol_reply(self):
        with self.assertRaisesRegex(ValueError, "waiting for id name and usiok: engine output closed"):
            self.run_fake("""
                import sys
                sys.stdin.readline()
                print('id name minase 3.9.0', file=sys.stderr)
                print('usiok', file=sys.stderr)
            """)

    def test_nonzero_exit_fails_after_successful_search(self):
        with self.assertRaisesRegex(ValueError, "engine exited with status 7"):
            self.transcript(USI, status=7)

    def test_error_line_fails_even_if_followed_by_success(self):
        commands = dict(USI, isready=["info string error: failed to load net", "readyok"])
        with self.assertRaisesRegex(ValueError, "waiting for readyok.*failed to load net"):
            self.transcript(commands)


if __name__ == "__main__":
    unittest.main()
