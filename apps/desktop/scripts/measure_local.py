#!/usr/bin/env python3
"""Compare USI search speed on whitebase and optionally measure the Rust JSON index.

Automatic build and measurement:
  compute python measure_local.py --build-whitebase-v3 --net /path/to/standard.nnue --out local.json

Manual example:
  python measure_local.py --net /path/to/standard.nnue --out local.json
    --engine B '/path/to/minase --protocol usi'
    --engine A-minimal '/path/to/minase-desktop --internal-usi-engine --protocol usi'
    --index-command '/path/to/examples/measure_index'
"""

import argparse
import hashlib
import json
import os
import platform
import queue
import re
import shlex
import signal
import statistics
import sys
import subprocess
import tempfile
import threading
import time
from pathlib import Path

for stream in (sys.stdout, sys.stderr):
    if hasattr(stream, "reconfigure"):
        stream.reconfigure(encoding="utf-8", errors="replace")

ROOT = Path(__file__).resolve().parents[3]
DESKTOP = ROOT / "apps/desktop"
TAURI = DESKTOP / "src-tauri"
RUST_TARGET = "x86_64-unknown-linux-gnu"
RUSTFLAGS = "-C target-cpu=x86-64-v3 -C llvm-args=-inline-threshold=1000"
CONFIGURATIONS = {
    "B": "native",
    "A-native-mimalloc": "mode-embedded-native,alloc-mimalloc",
    "A-native-std": "mode-embedded-native",
    "A-minimal-mimalloc": "mode-embedded-minimal,alloc-mimalloc",
    "A-minimal-std": "mode-embedded-minimal",
}
NETWORK_SHA = "546d2085eeadd7bf54f4e2d3dbe777cdbf6e77698ce3187377b17a2cf3f483c7"
# crates/minase/src/diagnostics/bench.rs, BENCH_POSITIONS.
POSITIONS = (
    ("initial",
     "lfcsgekgscfl/a1b1txot1b1a/mvrhdqndhrvm/pppppppppppp/3i4i3/12/12/3I4I3/PPPPPPPPPPPP/MVRHDNQDHRVM/A1B1TOXT1B1A/LFCSGKEGSCFL b"),
    ("game-2-ply-40",
     "lfcsgekgsc1l/a1b1txot1bfa/mvrhd1d4r/1p1p1p2+INpp/p1pi2pp4/4p1n5/9P2/3IP2P4/PPPP1PP1POPP/MVR1D2D1RVM/A1B1T1XT1B1A/LFCSGKEGSCFL b"),
    ("game-2-ply-60",
     "lfcsgekg1c1l/a1b1txo2s1a/mvrh1d6/1p1p1p2+IN+Op/p2i2ppB3/2p1p1n5/9P2/3IP2P4/PPPP1PP1P1PP/MVR1D2D1RVM/A3T1XT1B1A/LFCSGKEGSCFL b"),
    ("game-3-ply-310",
     "1q1b2ko3l/1d1h1ett1b1a/1dm7r1/1+g1psn1xpmv1/2pisghcip2/3+p5fpp/6N5/2P3PH4/4R2TMV2/3T1DBDG3/2H2OXS3A/Q2SGKE1FC1L b"),
    ("game-3-ply-465",
     "3+s1ok5/5ett4/12/3ps1x+bpm1+r/3i1g1cip+p1/4+b+pP5/4n2N4/7E4/12/12/4S+VD5/5KS1FC2 w"),
    ("game-4-ply-164",
     "2q1gekog3/4tddtsb2/fvrbs3h3/2mp1c1xp1v1/1ppip1ppi2m/5p6/3I5p2/1P2P1PPI3/1MPP4PN2/2VRDQD1+c3/2BHTOXR4/1FCSGKEGS1n1 b"),
    ("game-4-ply-246",
     "4gekog3/5d1ts3/1v1t8/2mp1c2p3/Xf1ipsppmx2/1pp9/3I8/1P2PpPN4/1MPP8/2V1OGHE3+d/R3T7/1FCSGK2S1+v+r b"),
    ("game-5-ply-170",
     "1hcs1ek3+P1/1f2gxgq4/m1rd1t2ton1/1v1pp3p1s1/2p3N5/1p3p2X3/3I4H3/1PP1PP2IQ2/L2P4P2+L/VC4D3V1/2F1TO1TC3/3SGKEGS1F1 b"),
    ("game-5-ply-255",
     "2cs1keh4/1f4g3o1/m2dtg4+H1/1v1pp7/11O/1pp9/3I1pQ4+V/1PPPPP2I3/L7P3/VC4+L5/2F1TEGT1F2/3SGK2S3 w"),
    ("game-6-ply-51",
     "l1c1gekgsc1l/a1bst2t1b1a/1vr1dq1dhrv1/mf1p1poxp1fm/pppih1ppippp/4pn6/1P1N8/P1PIPPPPIPPP/MF1PX1C1P3/2RHD1Q1HRVM/ACB1TODT1B1A/LV1SGKEGS1FL w"),
    ("game-6-ply-77",
     "l1c1gekgsc1l/3st2t1b1a/1vr1dq1dhrv1/a2p1poxp1fm/1p2h1ppippp/p4n6/1PFbf7/PN3PPPIPPP/MC1P1OC1P3/2RHD1Q1HRVM/A1B1T1DT1B1A/LV1SGKEGS1FL w"),
    ("game-8-ply-183",
     "l3g1k4l/a2stegt3a/m7d2m/p2+I+D+P+S4p/1F9h/10s1/P8f2/3P1PP2nc1/2R8P/4CTG1TF1A/A5XE1C2/L4K2Q2L w"),
    ("game-8-ply-275",
     "l5k4l/a2sge1t3a/12/p4+P5p/3+f3m2E1/1+I1+F5T2/P2C2P5/3P8/11P/11A/A3K7/L10L w"),
    ("game-10-ply-277",
     "+l+d4k4v/4exqhob2/1+rr5mc2/3tt5f1/5ppNp1p1/1m7p2/5P4P1/4O2Pi3/2+a3P3M1/3T2GDR2F/2S2GXEHV2/2Q3K1SC2 w"),
    ("game-10-ply-416",
     "4+l1k2+b1v/2+d3e5/6+m5/2+r9/8pNp1/5p3p2/6p3P1/2o9/5G6/6E4F/8+R1VC/6QKS3 b"),
)


class Engine:
    def __init__(self, command, timeout):
        self.command = command
        self.timeout = timeout
        self.lines = queue.Queue()

    def __enter__(self):
        self.stderr = tempfile.TemporaryFile(mode="w+t", encoding="utf-8")
        try:
            self.process = subprocess.Popen(
                self.command, stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                stderr=self.stderr, text=True, encoding="utf-8", bufsize=1,
                start_new_session=True,
            )
        except BaseException:
            self.stderr.close()
            raise
        self.reader = threading.Thread(target=self.read, daemon=True)
        try:
            self.reader.start()
        except BaseException:
            self.stop_group()
            self.process.wait()
            self.process.stdin.close()
            self.process.stdout.close()
            self.stderr.close()
            raise
        return self

    def read(self):
        try:
            for line in self.process.stdout:
                self.lines.put(line.rstrip("\r\n"))
        except Exception as error:
            self.lines.put(error)
        finally:
            self.lines.put(None)

    def send(self, command):
        self.process.stdin.write(command + "\n")
        self.process.stdin.flush()

    def receive(self, predicate):
        deadline = time.monotonic() + self.timeout
        lines = []
        while True:
            remaining = deadline - time.monotonic()
            if remaining <= 0:
                raise TimeoutError(f"{self.command}: USI response timeout")
            try:
                line = self.lines.get(timeout=remaining)
            except queue.Empty as error:
                raise TimeoutError(f"{self.command}: USI response timeout") from error
            if isinstance(line, Exception):
                raise line
            if line is None:
                raise RuntimeError(f"{self.command}: engine stdout closed")
            if line.startswith("info string error:"):
                raise RuntimeError(line)
            lines.append(line)
            if predicate(line):
                return lines

    def ready(self):
        self.send("isready")
        lines = self.receive(lambda line: line == "readyok")
        hashes = [line.removeprefix("info string network_sha256 ") for line in lines
                  if line.startswith("info string network_sha256 ")]
        if hashes != [NETWORK_SHA]:
            raise RuntimeError(f"unexpected network checksums: {hashes}")

    def stop_group(self):
        try:
            os.killpg(self.process.pid, signal.SIGKILL)
        except ProcessLookupError:
            pass  # The entire process group has already exited.

    def __exit__(self, exc_type, exc, traceback):
        try:
            if exc_type is None:
                self.send("quit")
                self.process.stdin.close()
                status = self.process.wait(timeout=self.timeout)
                if status != 0:
                    raise RuntimeError(f"engine exited with {status}")
        finally:
            try:
                # Also stop descendants if the group leader has already exited.
                self.stop_group()
                self.process.wait(timeout=5.0)
                self.reader.join(timeout=5.0)
                if self.reader.is_alive():
                    raise RuntimeError(f"{self.command}: engine output reader did not stop")
            finally:
                self.process.stdin.close()
                if not self.reader.is_alive():
                    self.process.stdout.close()
                self.stderr.seek(0)
                stderr = self.stderr.read()
                self.stderr.close()
                if stderr:
                    print(stderr, end="", file=sys.stderr)
        if exc_type is None:
            while not self.lines.empty():
                line = self.lines.get_nowait()
                if isinstance(line, Exception):
                    raise line
                if isinstance(line, str) and line.startswith("info string error:"):
                    raise RuntimeError(line)


def parse_search_result(name, lines, elapsed):
    if not any(line == "info string stop depth" or line.startswith("info string stop depth ")
               for line in lines):
        raise RuntimeError(f"{name}: missing depth stop reason")
    info = [line.split() for line in lines if line.startswith("info depth ")]
    if not info:
        raise RuntimeError(f"{name}: missing search info")
    fields = info[-1]
    try:
        depth = int(fields[2])
        if depth != 12:
            raise RuntimeError(f"{name}: expected depth 12, got {depth}")
        score_index = fields.index("score")
        score = fields[score_index + 1:score_index + 3]
        if len(score) != 2 or score[0] not in ("cp", "mate"):
            raise RuntimeError(f"{name}: invalid score: {score}")
        int(score[1])
        bound = fields[score_index + 3:score_index + 4]
        if bound and bound[0] in ("lowerbound", "upperbound"):
            score.extend(bound)
        nodes = int(fields[fields.index("nodes") + 1])
        if nodes <= 0:
            raise RuntimeError(f"{name}: expected positive nodes, got {nodes}")
        best = lines[-1].split()
        if len(best) < 2 or best[0] != "bestmove":
            raise RuntimeError(f"{name}: missing bestmove")
        square = r"(?:[1-9]|1[0-2])[a-l]"
        move = rf"(?:{square}){{2,3}}[+=?]?"
        if not re.fullmatch(move, best[1]):
            raise RuntimeError(f"{name}: invalid bestmove: {best[1]}")
        if len(best) != 2 and (len(best) != 4 or best[2] != "ponder"
                               or not re.fullmatch(move, best[3])):
            raise RuntimeError(f"{name}: invalid bestmove line: {lines[-1]}")
    except (ValueError, IndexError) as error:
        raise RuntimeError(f"{name}: invalid search info: {fields}") from error
    return dict(position=name, depth=depth, nodes=nodes, score=score,
                bestmove=best[1], elapsed_sec=elapsed)


def run_search(command, net, timeout):
    results = []
    with Engine(command, timeout) as engine:
        engine.send("usi")
        engine.receive(lambda line: line == "usiok")
        for name, value in (("RuleSet", "JCSA"), ("EvalFile", net),
                            ("Threads", 1), ("USI_Hash", 16)):
            engine.send(f"setoption name {name} value {value}")
        engine.ready()
        for name, sfen in POSITIONS:
            engine.send("usinewgame")
            engine.send(f"position sfen {sfen} - 1")
            # The preparation and hash-table clearing must precede the timer.
            engine.ready()
            start = time.perf_counter_ns()
            engine.send("go depth 12")
            lines = engine.receive(lambda line: line.startswith("bestmove "))
            elapsed = (time.perf_counter_ns() - start) / 1e9
            results.append(parse_search_result(name, lines, elapsed))
    total_nodes = sum(result["nodes"] for result in results)
    elapsed = sum(result["elapsed_sec"] for result in results)
    return dict(positions=results, total_nodes=total_nodes,
                elapsed_sec=elapsed, nps=total_nodes / elapsed)


def signature(run):
    return [(item["position"], item["depth"], item["nodes"], item["bestmove"], item["score"])
            for item in run["positions"]]


def verify_signature(reference, observed, label):
    if len(reference) != len(observed):
        raise RuntimeError(f"{label}: expected {len(reference)} positions, got {len(observed)}")
    for expected, actual in zip(reference, observed):
        if expected != actual:
            raise RuntimeError(f"{label}: expected {expected}, got {actual}")


def stats(values):
    return dict(rounds=values, median=statistics.median(values),
                spread=max(values) - min(values))


def build_whitebase_v3(directory, base_env):
    if "CARGO_ENCODED_RUSTFLAGS" in base_env:
        raise RuntimeError("CARGO_ENCODED_RUSTFLAGS must not be set")
    if (platform.node(), platform.system(), platform.machine()) != ("whitebase", "Linux", "x86_64"):
        raise RuntimeError(f"automatic measurement requires whitebase ({RUST_TARGET})")
    commands = {}
    artifacts = {}
    configs = {**CONFIGURATIONS, "measure_index": "mode-sidecar"}
    for name, features in configs.items():
        target_dir = directory / name
        env = {**base_env, "CARGO_TARGET_DIR": str(target_dir), "RUSTFLAGS": RUSTFLAGS}
        args = ["cargo", "build", "--locked", "--release", "--target", RUST_TARGET,
                "--no-default-features", "--features", features]
        release = target_dir / RUST_TARGET / "release"
        if name == "B":
            cwd = ROOT
            args += ["-p", "minase", "--bin", "minase"]
            binary = release / "minase"
        elif name == "measure_index":
            cwd = TAURI
            args += ["--example", "measure_index"]
            binary = release / "examples/measure_index"
        else:
            cwd = TAURI
            args += ["--bin", "minase-desktop"]
            binary = release / "minase-desktop"
        print(f"+ {args} (cwd={cwd})", flush=True)
        subprocess.run(args, cwd=cwd, env=env, check=True)
        with binary.open("rb") as file:
            digest = hashlib.file_digest(file, "sha256").hexdigest()
        size = binary.stat().st_size
        if size == 0:
            raise RuntimeError(f"empty built artifact: {binary}")
        artifacts[name] = dict(features=features, rustflags=RUSTFLAGS,
                               bytes=size, sha256=digest)
        if name == "measure_index":
            index_command = [str(binary)]
        else:
            commands[name] = [str(binary)]
            if name != "B":
                commands[name].append("--internal-usi-engine")
            commands[name] += ["--protocol", "usi"]
    if len({artifacts[name]["sha256"] for name in CONFIGURATIONS}) != len(CONFIGURATIONS):
        raise RuntimeError("the five engine configurations must produce distinct binaries")
    return commands, index_command, artifacts


def measure(args, commands, net, index_command, built_artifacts=None):
    prefix = ["taskset", "-c", str(args.cpu)]
    runs = {name: [] for name in commands}
    reference = None
    index_runs = []
    for round_index in range(args.rounds):
        # Rotate the starting configuration to vary the order across rounds.
        names = list(commands)
        if index_command:
            names.append(None)
        for name in names[round_index % len(names):] + names[:round_index % len(names)]:
            if name is None:
                index_runs.append(json.loads(subprocess.check_output(
                    prefix + index_command, text=True, timeout=args.timeout)))
                continue
            run = run_search(prefix + commands[name], net, args.timeout)
            observed = signature(run)
            if reference is None:
                reference = observed
            else:
                verify_signature(reference, observed, f"{name}, round {round_index + 1}")
            runs[name].append(run)
            print(f"{name} round {round_index + 1}: {run['elapsed_sec']:.3f}s "
                  f"{run['nps']:.0f} NPS", flush=True)
    summary = {name: {key: stats([run[key] for run in group])
                      for key in ("elapsed_sec", "nps")}
               for name, group in runs.items()}
    output = dict(network_sha256=NETWORK_SHA, cpu=args.cpu, depth=12,
                  commands=commands, runs=runs, summary=summary)
    if built_artifacts is not None:
        output["built_artifacts"] = built_artifacts
    if index_command:
        index_summary = {
            key: stats([run[key]["secs"] + run[key]["nanos"] / 1e9 for run in index_runs])
            for key in ("save", "load", "filter_and_sort")
        }
        output["json_index"] = dict(runs=index_runs, summary_sec=index_summary)
        for key, values in index_summary.items():
            print(f"JSON index {key}: {values['median']:.6f}s "
                  f"(spread {values['spread']:.6f}s)")
    args.out.write_text(json.dumps(output, indent=2) + "\n", encoding="utf-8")
    print(f"{'configuration':24} {'median s':>12} {'spread s':>12} "
          f"{'median NPS':>14} {'spread NPS':>14}")
    for name, values in summary.items():
        elapsed, nps = values["elapsed_sec"], values["nps"]
        print(f"{name:24} {elapsed['median']:12.3f} {elapsed['spread']:12.3f} "
              f"{nps['median']:14.0f} {nps['spread']:14.0f}")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--net", type=Path, required=True)
    parser.add_argument("--engine", nargs=2, action="append",
                        metavar=("NAME", "COMMAND"))
    parser.add_argument("--build-whitebase-v3", action="store_true")
    parser.add_argument("--rounds", type=int, default=3)
    parser.add_argument("--cpu", type=int, default=12)
    parser.add_argument("--timeout", type=float, default=600)
    parser.add_argument("--out", type=Path, required=True)
    parser.add_argument("--index-command", help="built measure_index example command")
    args = parser.parse_args()
    if args.rounds < 1 or args.timeout <= 0 or args.cpu < 0:
        parser.error("rounds and timeout must be positive; cpu must be nonnegative")
    if args.build_whitebase_v3:
        if args.engine or args.index_command or args.rounds != 3 or args.cpu != 12:
            parser.error("automatic build requires three rounds on CPU 12, without manual commands")
    elif not args.engine:
        parser.error("specify --engine or --build-whitebase-v3")
    net = args.net.resolve(strict=True)
    if any(char in str(net) for char in "\r\n"):
        parser.error("network path contains a newline")
    with net.open("rb") as file:
        if hashlib.file_digest(file, "sha256").hexdigest() != NETWORK_SHA:
            parser.error("standard evaluation network SHA-256 mismatch")
    if args.build_whitebase_v3:
        with tempfile.TemporaryDirectory(prefix="minase-whitebase-v3-") as directory:
            commands, index_command, artifacts = build_whitebase_v3(Path(directory), os.environ)
            args.out.write_text(json.dumps({"built_artifacts": artifacts}, indent=2) + "\n",
                                encoding="utf-8")
            measure(args, commands, net, index_command, artifacts)
    else:
        commands = {name: shlex.split(command) for name, command in args.engine}
        if len(commands) != len(args.engine) or any(not command for command in commands.values()):
            parser.error("engine names must be unique and commands nonempty")
        index_command = shlex.split(args.index_command) if args.index_command else None
        if args.index_command and not index_command:
            parser.error("index command must be nonempty")
        measure(args, commands, net, index_command)


if __name__ == "__main__":
    main()
