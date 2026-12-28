#!/usr/bin/env python3
"""Convert MNSD v3 files into a separate directory without changing the originals."""

import argparse
from dataclasses import dataclass
import hashlib
import json
import os
from pathlib import Path
import re
import shutil
import stat
import struct
import subprocess
import sys
import tempfile
from typing import BinaryIO, Callable

PRESETS = {"JCSA": "L0,P0,R1,E0", "LISHOGI": "L1,L2,P0,P3,R1,E1,E3"}
GROUPS = (("L0", "L1"), ("P0", "P1", "P2"), ("R1", "R2", "R3"), ("E0", "E2", "E3"))
MODIFIERS = ("L2", "L3", "P3", "P4", "P5", "P6", "E1")
CANONICAL_OPTIONS = (
    (("L0",), "lion-counter:protected"),
    (("L0", "L4"), "lion-counter:protected-non-lion"),
    (("L1",), "lion-counter:unconditional-non-lion"),
    (("L2",), "kirin-promotion-recapture"),
    (("L3",), "per-step-protection"),
    (("P0",), "promotion:standard"),
    (("P1",), "promotion:one-move-recovery"),
    (("P2",), "promotion:zone-with-entry-delay"),
    (("P3",), "lance-last-rank-rescue"),
    (("P4",), "go-between-last-rank-rescue"),
    (("P5",), "deferred-pawn-last-rank-only"),
    (("P6",), "forced-last-rank-promotion"),
    (("R1",), "repetition:fourfold-draw"),
    (("R2",), "repetition:forbid-any"),
    (("R3",), "repetition:forbid-fourth"),
    (("E0",), "exhaustion:standard"),
    (("E2",), "exhaustion:none"),
    (("E3",), "exhaustion:immediate-bare-king"),
    (("E1",), "royal-capture-only"),
)
V3_CODES = {code for required, _ in CANONICAL_OPTIONS for code in required}
CHUNK_SIZE = 1024 * 1024


def encode_rules(field: bytes) -> tuple[bytes, frozenset[str]]:
    name, _, padding = field.partition(b"\0")
    if any(padding) or not name.isascii():
        raise ValueError("invalid rule field encoding or NUL padding")
    text = name.decode("ascii").upper()
    tokens = PRESETS.get(text, text).split(",")
    codes = frozenset(tokens)
    if len(codes) != len(tokens) or not codes.issubset(V3_CODES):
        raise ValueError("unknown or duplicate v3 rule code")
    values = []
    for group in GROUPS:
        selected = codes.intersection(group)
        if len(selected) != 1:
            raise ValueError(f"expected one rule from {group}")
        values.append(group.index(next(iter(selected))) + 1)
    if "L4" in codes and "L1" in codes:
        raise ValueError("L4 requires L0")
    values[0] = 3 if "L1" in codes else 2 if "L4" in codes else 1
    values.append(sum(1 << bit for bit, code in enumerate(MODIFIERS) if code in codes))
    return bytes(values) + bytes(27), codes


def expected_rule_set(codes: frozenset[str]) -> str:
    return "+".join(
        option
        for required, option in CANONICAL_OPTIONS
        if codes.issuperset(required) and (required != ("L0",) or "L4" not in codes)
    )


@dataclass(frozen=True)
class Conversion:
    source: Path
    destination: Path
    size: int
    header: bytes
    rules: bytes
    rule_set: str
    game_count: int
    entry_count: int


def vacant(path: Path) -> None:
    if os.path.lexists(path):
        raise FileExistsError(f"destination already exists: {path}")


def preflight(sources: list[Path], output_dir: Path, ledger: Path) -> list[Conversion]:
    if not sources:
        raise ValueError("no inputs")
    vacant(ledger)
    if not ledger.parent.is_dir() or not output_dir.is_dir():
        raise ValueError("output and ledger directories must already exist")
    destinations = {Path(os.path.realpath(ledger.parent, strict=True)) / ledger.name}
    output_parent = Path(os.path.realpath(output_dir, strict=True))
    jobs = []
    for source in sources:
        destination = output_dir / source.name
        try:
            if source.suffix != ".mnsd":
                raise ValueError("input must have a .mnsd suffix")
            if os.path.lexists(destination):
                try:
                    same_file = os.path.samefile(source, destination)
                except OSError:
                    # An unresolved link still occupies the destination.
                    same_file = False
                if same_file:
                    raise ValueError(f"input/output alias: {destination}")
                vacant(destination)
            key = output_parent / destination.name
            if key in destinations:
                raise ValueError(f"duplicate destination: {destination}")
            destinations.add(key)
            if not stat.S_ISREG(source.stat().st_mode):
                raise ValueError("input is not a regular file")
            with source.open("rb") as stream:
                info = os.fstat(stream.fileno())
                if not stat.S_ISREG(info.st_mode):
                    raise ValueError("input is not a regular file")
                header = stream.read(152)
            if len(header) != 152:
                raise ValueError("truncated 152-byte header")
            if header[:8] != b"MNSD\x03\0\0\0":
                raise ValueError("not an MNSD v3 header")
            rules, codes = encode_rules(header[8:40])
            if re.fullmatch(rb"[0-9a-fA-F]{40}", header[40:80]) is None:
                raise ValueError("invalid generation commit")
            kind = header[112]
            if kind > 2:
                raise ValueError("invalid teacher kind")
            if any(header[113:120]):
                raise ValueError("nonzero reserved header bytes")
            if kind == 2 and (any(header[80:112]) or any(header[120:128])):
                raise ValueError("nonzero no-search checksum or budget")
            games, entries = struct.unpack_from("<QQ", header, 136)
            jobs.append(Conversion(source, destination, info.st_size, header, rules,
                                   expected_rule_set(codes), games, entries))
        except (OSError, ValueError) as error:
            raise ValueError(f"{source}: {error}") from error
    if shutil.disk_usage(output_dir).free <= sum(job.size for job in jobs):
        raise ValueError(f"insufficient free space in {output_dir}")
    return jobs


def digest_tail(stream: BinaryIO, prefix: bytes) -> tuple[str, bytes]:
    whole = hashlib.sha256(prefix)
    tail = hashlib.sha256()
    for chunk in iter(lambda: stream.read(CHUNK_SIZE), b""):
        whole.update(chunk)
        tail.update(chunk)
    return whole.hexdigest(), tail.digest()


def convert(job: Conversion, inspect: Callable[[Path], str]) -> dict:
    with tempfile.NamedTemporaryFile(dir=job.destination.parent, delete=False) as output:
        temporary = Path(output.name)
        try:
            with job.source.open("rb") as source:
                if source.read(152) != job.header:
                    raise ValueError("input header changed after preflight")
                output.write(b"MNSD\x04\0\0\0" + job.rules + job.header[40:])
                source_hash = hashlib.sha256(job.header)
                source_tail = hashlib.sha256(job.header[40:])
                for chunk in iter(lambda: source.read(CHUNK_SIZE), b""):
                    output.write(chunk)
                    source_hash.update(chunk)
                    source_tail.update(chunk)
            output.flush()
            if os.fstat(output.fileno()).st_size != job.size:
                raise ValueError("output length differs from preflight input length")
            with temporary.open("rb") as written:
                output_hash, output_tail = digest_tail(written, written.read(40))
            if output_tail != source_tail.digest():
                raise ValueError("SHA-256 differs at offsets 40..EOF")
            lines = inspect(temporary).splitlines()
            for key, expected in (("rule_set", job.rule_set), ("games", job.game_count),
                                  ("entries", job.entry_count)):
                if [line for line in lines if line.startswith(f"{key}:")] != [f"{key}: {expected}"]:
                    raise ValueError(f"inspect {key} does not match {expected}")
            os.fsync(output.fileno())
            os.link(temporary, job.destination)
            return {"input_path": str(job.source), "input_sha256": source_hash.hexdigest(),
                    "output_path": str(job.destination), "output_sha256": output_hash,
                    "rule_set": job.rule_set, "game_count": job.game_count,
                    "entry_count": job.entry_count}
        finally:
            temporary.unlink()


def migrate(sources: list[Path], output_dir: Path, ledger: Path,
            inspect: Callable[[Path], str]) -> None:
    jobs = preflight(sources, output_dir, ledger)
    stream = ledger.open("x", encoding="utf-8")
    confirmed = 0
    try:
        with stream:
            for job in jobs:
                try:
                    entry = convert(job, inspect)
                except (OSError, ValueError, subprocess.CalledProcessError) as error:
                    raise ValueError(f"{job.source} -> {job.destination}: {error}") from error
                confirmed += 1
                line = json.dumps(entry, ensure_ascii=True)
                try:
                    stream.write(line + "\n")
                    stream.flush()
                    os.fsync(stream.fileno())
                except OSError as error:
                    print(f"Output confirmed but ledger entry not recorded: {line}", file=sys.stderr)
                    raise ValueError(f"cannot record conversion in {ledger}: {error}") from error
    finally:
        if not confirmed:
            ledger.unlink()


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--minase", required=True, type=Path, help="Path to the version-4 reader")
    parser.add_argument("--output-dir", required=True, type=Path)
    parser.add_argument("--ledger", required=True, type=Path, help="New JSON Lines file")
    parser.add_argument("inputs", nargs="+", type=Path)
    args = parser.parse_args()

    try:
        binary = Path(os.path.realpath(args.minase, strict=True))
        if not binary.is_file() or not os.access(binary, os.X_OK):
            raise ValueError(f"minase is not an executable regular file: {binary}")

        def inspect(path: Path) -> str:
            return subprocess.run([str(binary), "data", "selfplay", "inspect", str(path)],
                                  text=True, stdout=subprocess.PIPE, check=True).stdout

        migrate(args.inputs, args.output_dir, args.ledger, inspect)
    except (OSError, ValueError) as error:
        parser.exit(1, f"{error}\n")


if __name__ == "__main__":
    main()
