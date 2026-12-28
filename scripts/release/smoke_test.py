#!/usr/bin/env python3
"""Exercise a released engine using a fixed evaluation network."""

from __future__ import annotations

import re
import subprocess
import sys
from pathlib import Path
from queue import Empty, Queue
from threading import Thread
from time import monotonic

from dist import ArgumentParser, parse_version


def engine_error(line: str) -> bool:
    return line.startswith(("info string error:", "Error", "Illegal", "tellusererror"))


def check_identity(name: str, version: str) -> None:
    if name != f"minase {version}":
        raise ValueError(f"expected engine name 'minase {version}', got {name!r}")


def cecp_features(line: str) -> dict[str, str]:
    if not line.startswith("feature "):
        return {}
    return {key: quoted or plain for key, quoted, plain in
            re.findall(r'(\w+)=(?:"([^"]*)"|([^\s"]+))', line.removeprefix("feature "))}


def check_bestmove(line: str) -> None:
    fields = line.split()
    if len(fields) < 2 or fields[1] == "resign":
        raise ValueError(f"expected a non-resigning bestmove, got {line!r}")


class Session:
    def __init__(self, process, timeout):
        self.process = process
        self.timeout = timeout
        self.lines = Queue()
        self.reader = Thread(target=self.read_output)
        self.reader.start()

    def read_output(self):
        try:
            for line in self.process.stdout:
                print(line, end="", flush=True)
                self.lines.put(line.rstrip("\r\n"))
        except OSError as exc:
            self.lines.put(exc)
        finally:
            self.lines.put(None)

    def send(self, *commands):
        self.process.stdin.write("\n".join(commands) + "\n")
        self.process.stdin.flush()

    def wait_for(self, expected, accept, *, commands=(), allow_eof=False):
        deadline = monotonic() + self.timeout
        try:
            if commands:
                self.send(*commands)
            while True:
                remaining = deadline - monotonic()
                if remaining <= 0:
                    raise Empty
                line = self.lines.get(timeout=remaining)
                if line is None:
                    if allow_eof:
                        return
                    raise ValueError("engine output closed")
                if isinstance(line, OSError):
                    raise line
                if engine_error(line):
                    raise ValueError(f"engine reported {line!r}")
                if accept(line):
                    return
        except Empty:
            raise ValueError(f"waiting for {expected}: timed out after {self.timeout:g} seconds") from None
        except (OSError, ValueError) as exc:
            raise ValueError(f"waiting for {expected}: {exc}") from exc

    def quit(self):
        deadline = monotonic() + self.timeout
        self.wait_for("clean exit after quit", lambda _: False, commands=("quit",), allow_eof=True)
        try:
            status = self.process.wait(timeout=max(0, deadline - monotonic()))
        except subprocess.TimeoutExpired:
            raise ValueError("waiting for clean exit after quit: engine did not exit") from None
        if status:
            raise ValueError(f"waiting for clean exit after quit: engine exited with status {status}")


def usi(session: Session, net: Path, version: str) -> None:
    identified = False

    def handshake(line):
        nonlocal identified
        if line.startswith("id name "):
            check_identity(line.removeprefix("id name "), version)
            identified = True
        if line == "usiok" and not identified:
            raise ValueError("received usiok without id name")
        return line == "usiok"

    def move(line):
        if line.split(maxsplit=1)[:1] != ["bestmove"]:
            return False
        check_bestmove(line)
        return True

    session.wait_for("id name and usiok", handshake, commands=("usi",))
    session.wait_for("readyok", lambda line: line == "readyok", commands=(
        "setoption name RuleSet value JCSA", f"setoption name EvalFile value {net}",
        "setoption name USI_Hash value 1", "isready",
    ))
    session.wait_for("bestmove", move, commands=("usinewgame", "position startpos", "go depth 1"))


def cecp(session: Session, net: Path, version: str) -> None:
    identified = False
    moved = False

    def handshake(line):
        nonlocal identified
        features = cecp_features(line)
        if "myname" in features:
            check_identity(features["myname"], version)
            identified = True
        if features.get("done") == "1" and not identified:
            raise ValueError("received feature done=1 without myname")
        return features.get("done") == "1"

    def pong(line):
        nonlocal moved
        fields = line.split()
        if len(fields) >= 2 and fields[0] == "move":
            moved = True
        if line == "pong 1" and not moved:
            raise ValueError("received pong 1 without a move")
        return line == "pong 1"

    session.wait_for("feature myname and done=1", handshake, commands=("xboard", "protover 2"))
    session.wait_for("move and pong 1", pong, commands=(
        "variant chu", "option RuleSet=JCSA", f"option EvalFile={net}",
        "memory 1", "new", "sd 1", "go", "ping 1",
    ))


def run_protocol(command: list[str], protocol: str, net: Path, version: str, timeout: float = 60) -> None:
    try:
        process = subprocess.Popen([*command, "--protocol", protocol], stdin=subprocess.PIPE,
                                   stdout=subprocess.PIPE, stderr=subprocess.STDOUT,
                                   text=True, encoding="utf-8", errors="replace")
    except OSError as exc:
        raise ValueError(f"{protocol}: cannot start engine: {exc}") from exc
    with process:
        session = Session(process, timeout)
        try:
            {"usi": usi, "cecp": cecp}[protocol](session, net, version)
            session.quit()
        except ValueError as exc:
            raise ValueError(f"{protocol}: {exc}") from exc
        finally:
            if process.poll() is None:
                process.kill()
            process.wait()
            session.reader.join()
            # Broken stdin after a child failure must not mask that failure.
            try:
                process.stdin.close()
            except BrokenPipeError:
                pass


def main(argv: list[str] | None = None) -> int:
    args = list(sys.argv[1:] if argv is None else argv)
    prefix = []
    if "--" in args:
        separator = args.index("--")
        args, prefix = args[:separator], args[separator + 1:]
    parser = ArgumentParser(description=__doc__)
    parser.add_argument("--engine", required=True, type=Path)
    parser.add_argument("--net", required=True, type=Path)
    parser.add_argument("--version", required=True, type=parse_version)
    parser.add_argument("--protocol", choices=("usi", "cecp", "both"), default="both")
    options = parser.parse_args(args)
    try:
        engine = options.engine.resolve(strict=True)
        net = options.net.resolve(strict=True)
        if not net.is_file() or "\r" in str(net) or "\n" in str(net):
            raise ValueError(f"invalid evaluation network path: {str(net)!r}")
        protocols = ("usi", "cecp") if options.protocol == "both" else (options.protocol,)
        for protocol in protocols:
            run_protocol([*prefix, str(engine)], protocol, net, options.version)
    except (ValueError, OSError) as exc:
        parser.error(" ".join(str(exc).splitlines()))
    return 0


if __name__ == "__main__":
    sys.exit(main())
