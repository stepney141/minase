#!/usr/bin/env python3
"""Diagnose the last verified lines saved by measure_final.py (conditions M and NS)."""

import argparse
import csv
import json
from pathlib import Path
import re
import subprocess


def positive(value: str) -> int:
    number = int(value)
    if number < 1:
        raise argparse.ArgumentTypeError("expected a positive integer")
    return number


def select_inputs(records_path: Path, positions_path: Path, only: str | None):
    measurement = json.loads(records_path.read_text(encoding="utf-8"))
    if measurement["cond"] not in {"cond-m", "cond-ns"}:
        raise ValueError(f"{records_path}: expected condition M or NS")

    with positions_path.open(encoding="utf-8", newline="") as file:
        positions = {}
        for row in csv.DictReader(file):
            name = row["id"]
            if name in positions:
                raise ValueError(f"{positions_path}: duplicate ID {name}")
            positions[name] = row["sfen"]

    seen = set()
    for record in measurement["records"]:
        name = record["id"]
        if not re.fullmatch(r"[A-Za-z0-9_-]+", name) or name in seen:
            raise ValueError(f"{records_path}: invalid or duplicate ID {name!r}")
        seen.add(name)
        if only is not None and name != only:
            continue
        sfen = positions[name]
        if record["rules"] != "JCSA" or record["error"] is not None:
            raise ValueError(f"{name}: expected a successful JCSA record")
        line = record["moves"]
        shortest = record["shortest"]
        verified = record["stats"]["verified"] == "mate"
        if not verified and not record["replay_verified"] and shortest is None and line == []:
            yield name, sfen, None
            continue
        if (
            not verified
            or not record["replay_verified"]
            or record["trailing_escape_violation"]
            or shortest is None
            or shortest["status"] not in {"exact", "upper_bound"}
            or not isinstance(line, list)
            or not line
            or not all(isinstance(move, str) and move and not any(c.isspace() for c in move) for move in line)
            or len(line) != shortest["plies"]
        ):
            raise ValueError(f"{name}: inconsistent verified upper-bound record")
        yield name, sfen, line
    if only is not None and only not in seen:
        raise ValueError(f"{records_path}: no record named {only}")


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", required=True, type=Path, help="compiled phase 0 diagnostic")
    parser.add_argument("--records", required=True, type=Path, help="final-cond-m.json or final-cond-ns.json")
    parser.add_argument("--positions", required=True, type=Path, help="source CSV with id and sfen columns")
    parser.add_argument("--budget", required=True, type=positive, help="shared visit limit per work")
    parser.add_argument("--hash-mib", required=True, type=positive)
    parser.add_argument("--out-dir", required=True, type=Path, help="new directory for coverage and per-work CSVs")
    parser.add_argument("--only", help="run one record by ID")
    args = parser.parse_args()

    entries = list(select_inputs(args.records, args.positions, args.only))
    if not entries:
        raise ValueError(f"{args.records}: no records to diagnose")
    args.out_dir.mkdir(parents=True)
    with (args.out_dir / "coverage.csv").open("w", encoding="utf-8", newline="") as file:
        coverage = csv.writer(file)
        coverage.writerow(("id", "status", "upper_bound"))
        for name, sfen, line in entries:
            if line is None:
                print(f"{name}: no_verified_upper_bound", flush=True)
                coverage.writerow((name, "no_verified_upper_bound", ""))
            else:
                print(f"{name}:", flush=True)
                result = subprocess.run(
                    [
                        args.binary.resolve(), "alt-checks", sfen, " ".join(line),
                        str(args.budget), str(args.hash_mib), args.out_dir / f"{name}.csv",
                    ],
                    check=False,
                )
                if result.returncode != 0:
                    raise SystemExit(f"{name}: diagnostic exited with status {result.returncode}")
                coverage.writerow((name, "diagnosed", len(line)))


if __name__ == "__main__":
    main()
