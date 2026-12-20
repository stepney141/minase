#!/usr/bin/env python3
import argparse
from collections.abc import Iterable
import csv
from dataclasses import dataclass
import json
from pathlib import Path
import subprocess
import sys
from tempfile import NamedTemporaryFile


AUDITS = "/home/stepney141/board-games/minase/data/audits"
COMMON_OPTIONS = (
    "--strategy", "pn", "--exit", "timed", "--frontier", "dfs", "--reply-order", "closing",
    "--sharing", "exits", "--early-arrivals", "expand", "--pn-stall", "sweep",
    "--reply-hints", "line-and-checked", "--finite-window", "12", "--memory-budget-mib", "14336",
)
CANDIDATE_OPTIONS = {
    "baseline": (),
    "reply-order": ("--pn-reply-order", "closing"),
    "line-reach": ("--witness-rule", "line-reach"),
    "line-reach-baseline": ("--witness-rule", "ply"),
    "segmented": ("--arrays", "segmented"),
    "packed": ("--keys", "packed"),
    "regenerate": ("--untried-replies", "regenerate"),
}
LINE_REACH = ("line-reach", "line-reach-baseline")
MEMORY_CANDIDATES = ("segmented", "packed", "regenerate")
GRAPH_STOPS = {"vertex_limit", "memory_budget", "edge_limit"}
CLASSES = ("graph_size", "visits_only", "other")
KINDS = ("targets", "controls")
CONTROLS_FIELDS = (
    "ply", "move", "round", "vertices", "visits", "prior_certificate", "visit_limit", "vertex_limit",
)
EXCLUDED_FIELDS = ("ply", "move", "last_reason")
TARGETS_FIELDS = (
    "ply", "move", "class", "reason", "round", "vertices", "visits", "prior_certificate",
    "counted_peak_bytes", "visit_limit", "vertex_limit",
)


@dataclass(frozen=True)
class ProbeConfig:
    candidate: str
    kind: str
    cert_dir: Path
    tool: Path
    checker: Path
    out: Path
    cpu: int
    visits: int | None = None
    vertices: int | None = None
    final_certificate: int | None = None
    checkpoint_vertices: int | None = None

    @property
    def records_checkpoint(self):
        return self.kind == "targets" and self.candidate in ("baseline", *MEMORY_CANDIDATES)

    def __post_init__(self):
        if self.cpu < 0:
            raise ValueError("--cpu must be a logical CPU number")
        if self.checkpoint_vertices is not None and self.checkpoint_vertices <= 0:
            raise ValueError("--checkpoint-vertices must be positive")
        if self.kind == "targets" and not (
            self.visits is not None and self.visits > 0
            and self.vertices is not None and self.vertices > 0
        ):
            raise ValueError("targets require positive --visits and --vertices")
        if self.candidate in LINE_REACH and not (
            self.final_certificate is not None and self.final_certificate >= 0
        ):
            raise ValueError(f"{self.candidate} requires a nonnegative --final-certificate")


def branch_id(row):
    return row["ply"], row["move"]


def departure(key):
    ply, move = key
    return {"ply": ply, "move": move}


def indexed(rows):
    result = {}
    for row in rows:
        key = branch_id(row)
        if key in result:
            raise ValueError(f"duplicate branch: {key}")
        result[key] = row
    return result


def validate_result(row):
    if row["result"] not in ("verified", "unresolved"):
        raise ValueError(f"unknown result for {branch_id(row)}: {row['result']}")


def attempt_rows(rounds):
    for rows in rounds:
        for row in rows:
            validate_result(row)
            yield row


def attempt_record(row):
    return {
        **{name: row[name] for name in CONTROLS_FIELDS if name != "visits"},
        "visits": row["visits"]["total"],
    }


def target_rows(rounds):
    targets = []
    last = {branch_id(row): row for row in attempt_rows(rounds)}
    for _, row in sorted(last.items()):
        if row["result"] == "verified":
            continue
        reason = row["reason"]
        group = "graph_size" if reason in GRAPH_STOPS else "visits_only" if reason == "visit_limit" else "other"
        targets.append({
            **attempt_record(row), "class": group, "reason": reason,
            "counted_peak_bytes": row["resources"]["counted_peak_bytes"],
        })
    return targets


def control_rows(rounds, sample):
    sample = indexed(sample)
    last_reasons, verified = {}, {}
    for row in attempt_rows(rounds):
        key = branch_id(row)
        if key in sample:
            last_reasons[key] = row["reason"]
            if row["result"] == "verified":
                verified[key] = row
    controls, excluded = [], []
    for key in sample:
        if key in verified:
            controls.append(attempt_record(verified[key]))
        else:
            # A missing attempt has no observed stop reason.
            excluded.append({**departure(key), "last_reason": last_reasons.get(key, "not_attempted")})
    return controls, excluded


def read_jsonl(path):
    with path.open(encoding="utf-8") as stream:
        for line in stream:
            yield json.loads(line)


def read_listing(path, *, extra_integers=(), extra_fields=()):
    integer_fields = ("ply", *extra_integers)
    with path.open(newline="", encoding="utf-8") as stream:
        reader = csv.DictReader(stream)
        if not set((*integer_fields, "move", *extra_fields)).issubset(reader.fieldnames or ()):
            raise ValueError(f"missing listing fields in {path}")
        for row in reader:
            for field in integer_fields:
                row[field] = int(row[field])
            if row["ply"] <= 0 or not row["move"]:
                raise ValueError(f"invalid departure in {path}: {branch_id(row)}")
            yield row


def write_csv(path, rows, fields):
    with path.open("w", newline="", encoding="utf-8") as stream:
        writer = csv.DictWriter(stream, fieldnames=fields)
        writer.writeheader()
        writer.writerows(rows)


def write_controls(out, rounds, sample):
    controls, excluded = control_rows(rounds, sample)
    write_csv(out, controls, CONTROLS_FIELDS)
    write_csv(out.with_name(out.name + ".excluded.csv"), excluded, EXCLUDED_FIELDS)
    for row in excluded:
        print(f"excluded control {row['ply']} {row['move']}: {row['last_reason']}", file=sys.stderr)


def import_baseline(round_path, targets, out_dir):
    baseline = indexed(read_jsonl(round_path))
    selected = []
    for key, entry in indexed(targets).items():
        if key not in baseline:
            raise ValueError(f"no baseline attempt for {key}")
        row = baseline[key]
        if row["prior_certificate"] != entry["prior_certificate"]:
            raise ValueError(
                f"baseline prior_certificate differs for {key}: "
                f"expected {entry['prior_certificate']}, got {row['prior_certificate']}"
            )
        validate_result(row)
        selected.append(row)
    out_dir.mkdir(parents=True, exist_ok=True)
    with (out_dir / "baseline.targets.jsonl").open("x", encoding="utf-8") as stream:
        for row in selected:
            write_line(stream, row)


def probe_arguments(cfg, row):
    ply, move = branch_id(row)
    final_snapshot = cfg.candidate in LINE_REACH
    upto = cfg.final_certificate if final_snapshot else row["prior_certificate"]
    if cfg.kind == "targets":
        visits, vertices = cfg.visits, cfg.vertices
    else:
        visits, vertices = row["visit_limit"], row["vertex_limit"]
    options = list(CANDIDATE_OPTIONS[cfg.candidate])
    if cfg.kind == "controls" and final_snapshot:
        options.append("--exclude-dependents")
    if cfg.records_checkpoint:
        checkpoint = cfg.checkpoint_vertices if cfg.checkpoint_vertices is not None else row["vertices"]
        options.extend(("--checkpoint-vertices", str(checkpoint)))
    if upto < 0 or visits <= 0 or vertices <= 0:
        raise ValueError(f"invalid snapshot or budget for {branch_id(row)}")
    return [
        str(cfg.tool.resolve()), "probe", "--cert-dir", str(cfg.cert_dir.resolve()),
        "--checker", str(cfg.checker.resolve()), "--upto", str(upto), "--ply", str(ply), "--move", move,
        *COMMON_OPTIONS, *options, str(visits), str(vertices),
    ]


def launch_probe(command):
    return subprocess.run(command, capture_output=True, encoding="utf-8", check=False)


def time_fields(path):
    fields = {}
    for line in path.read_text(encoding="utf-8").splitlines():
        label, _, value = line.lstrip().partition(": ")
        if label == "Maximum resident set size (kbytes)":
            fields["max_rss_kib"] = int(value)
        if label == "Elapsed (wall clock) time (h:mm:ss or m:ss)":
            fields["elapsed_seconds"] = sum(
                float(part) * 60**i for i, part in enumerate(reversed(value.split(":")))
            )
    return fields


def write_line(stream, row):
    stream.write(json.dumps(row, ensure_ascii=False) + "\n")
    stream.flush()


def read_results(path):
    if not path.exists():
        return {}  # No completed probes in this candidate/kind yet.
    rows = indexed(read_jsonl(path))
    for row in rows.values():
        validate_result(row)
    return rows


def run_probes(cfg, listing, *, launch=launch_probe):
    branches = indexed(listing)
    out = cfg.out.resolve()
    out.mkdir(parents=True, exist_ok=True)
    stem = f"{cfg.candidate}.{cfg.kind}"
    path = out / f"{stem}.jsonl"
    completed = read_results(path)
    prefix = [
        "systemd-run", "--user", "--wait", "--pipe", "--collect", "--quiet", "--slice=compute.slice",
        "-p", "MemoryMax=16G", "-p", "MemorySwapMax=0", "-p", f"InaccessiblePaths={AUDITS}",
        f"--working-directory={out}", "--setenv=LC_ALL=C", "--",
    ]
    with path.open("a", encoding="utf-8") as results, (out / f"{stem}.commands.jsonl").open(
        "a", encoding="utf-8"
    ) as commands:
        for key, entry in branches.items():
            if key in completed:
                continue
            arguments = probe_arguments(cfg, entry)
            with NamedTemporaryFile(dir=out) as timing:
                command = [*prefix, "/usr/bin/time", "-v", "-o", timing.name,
                           "taskset", "-c", str(cfg.cpu), *arguments]
                process = launch(command)
                fields = time_fields(Path(timing.name))
            wall = fields.get("elapsed_seconds")
            write_line(commands, {
                **departure(key), "command": command, "returncode": process.returncode,
                "elapsed_seconds": wall, "max_rss_kib": fields.get("max_rss_kib"),
                "stderr": process.stderr,
            })
            if process.returncode:
                raise ValueError(f"{stem} probe {key} exited {process.returncode}: {process.stderr.strip()}")
            if len(fields) != 2:
                raise ValueError(f"{stem} probe {key} did not report GNU time measurements")
            row = json.loads(process.stdout)
            if branch_id(row) != key:
                raise ValueError(f"probe reported {branch_id(row)} for requested branch {key}")
            validate_result(row)
            row["elapsed_seconds"] = wall
            write_line(results, row)


def outcomes(logs, name, kind):
    return logs.get(name, {}).get(kind, {})


def counted(branches):
    return {"count": len(branches), "branches": branches}


def search_report(name, targets, controls, logs):
    target_results = outcomes(logs, name, "targets")
    control_results = outcomes(logs, name, "controls")
    compare_to = name == "line-reach"
    baseline_targets = outcomes(logs, "line-reach-baseline", "targets")
    baseline_controls = outcomes(logs, "line-reach-baseline", "controls")
    new, lost = [], []
    missing_targets = missing_controls = 0
    for key in targets:
        if key not in target_results or (compare_to and key not in baseline_targets):
            missing_targets += 1
        elif target_results[key]["result"] == "verified" and (
            not compare_to or baseline_targets[key]["result"] == "unresolved"
        ):
            new.append(departure(key))
    for key in controls:
        if key not in control_results or (compare_to and key not in baseline_controls):
            missing_controls += 1
        elif control_results[key]["result"] == "unresolved" and (
            not compare_to or baseline_controls[key]["result"] == "verified"
        ):
            lost.append(departure(key))
    if missing_targets or missing_controls:
        decision, reason = "保留", "missing_runs"
    elif lost:
        decision, reason = "不採用", "controls_lost"
    elif not new:
        decision, reason = "不採用", "no_new_verified"
    else:
        decision, reason = "採用", None
    return {
        "decision": decision, "decision_reason": reason,
        "missing_targets": missing_targets, "missing_controls": missing_controls,
        "new_verified": counted(new), "lost_verified": counted(lost),
    }


def memory_report(name, targets, logs):
    results = outcomes(logs, name, "targets")
    baseline = outcomes(logs, "baseline", "targets")
    missing = 0
    new, not_reached, mismatched, not_reduced = [], [], [], []
    for key in targets:
        candidate = results.get(key)
        if candidate is not None and candidate["result"] == "verified":
            new.append(departure(key))
        if candidate is None or key not in baseline:
            missing += 1
            continue
        actual, expected = candidate["checkpoint"], baseline[key]["checkpoint"]
        if actual is None or expected is None:
            not_reached.append(departure(key))
            continue
        if actual["visits"]["total"] != expected["visits"]["total"]:
            mismatched.append(departure(key))
        if actual["counted_bytes"] >= expected["counted_bytes"]:
            not_reduced.append(departure(key))

    failures = {
        "checkpoint_not_reached": not_reached, "visit_mismatch": mismatched,
        "counted_bytes_not_reduced": not_reduced,
    }
    if missing:
        decision, reason = "保留", "missing_runs"
    elif any(failures.values()):
        decision, reason = "不採用", next(code for code, branches in failures.items() if branches)
    elif not new:
        decision, reason = "不採用", "no_new_verified"
    else:
        decision, reason = "採用", None
    return {
        "decision": decision, "decision_reason": reason, "missing_targets": missing,
        "new_verified": counted(new), **failures,
    }


def summarize(targets, controls, logs, *, controls_excluded=0):
    cohorts = {group: [] for group in CLASSES}
    for key, row in indexed(targets).items():
        cohorts[row["class"]].append(key)
    sample = indexed(controls)

    def compare(cohort):
        return {
            "reply-order": search_report("reply-order", cohort, sample, logs),
            "line-reach": search_report("line-reach", cohort, sample, logs),
            **{name: memory_report(name, cohort, logs) for name in MEMORY_CANDIDATES},
        }

    return {
        "targets": {group: {"count": len(keys), "plies": [ply for ply, _ in keys]}
                    for group, keys in cohorts.items()},
        "controls": len(sample),
        "controls_excluded": controls_excluded,
        "candidates": compare(cohorts["graph_size"]),
        "visits_only_comparison": compare(cohorts["visits_only"]),
    }


def branch_reports(targets, logs) -> Iterable[dict]:
    for entry in targets:
        key = branch_id(entry)
        record = {**departure(key), "class": entry["class"]}
        for name in CANDIDATE_OPTIONS:
            row = outcomes(logs, name, "targets").get(key)
            if row is None:
                continue
            record.update({f"{name}_{field}": row[field] for field in ("result", "reason", "vertices")})
            if name == "baseline" and "round" in row:
                # The official sweep measures search and verification per branch, not process wall time.
                elapsed = row["generation_seconds"] + row["verification_seconds"]
            else:
                elapsed = row["elapsed_seconds"]
            record[f"{name}_elapsed_seconds"] = elapsed
            record[f"{name}_visits"] = row["visits"]["total"]
            record[f"{name}_counted_peak_bytes"] = row["resources"]["counted_peak_bytes"]
            record[f"{name}_vm_hwm_kib"] = row["resources"]["vm_hwm_kib"]
        yield record


def write_reports(args):
    targets = list(read_listing(args.targets))
    sample = list(read_listing(args.controls))
    logs = {name: {kind: read_results(args.out_dir / f"{name}.{kind}.jsonl") for kind in KINDS}
            for name in CANDIDATE_OPTIONS}
    excluded = 0
    if args.controls_excluded is not None:
        excluded = len(indexed(read_listing(args.controls_excluded, extra_fields=("last_reason",))))
    report = summarize(targets, sample, logs, controls_excluded=excluded)
    fields = ("result", "reason", "vertices", "visits", "counted_peak_bytes", "vm_hwm_kib", "elapsed_seconds")
    write_csv(args.out_dir / "branches.csv", branch_reports(targets, logs), (
        "ply", "move", "class", *(f"{name}_{field}" for name in CANDIDATE_OPTIONS for field in fields),
    ))
    with args.out.open("w", encoding="utf-8") as stream:
        json.dump(report, stream, ensure_ascii=False, indent=2)
        stream.write("\n")


def main():
    parser = argparse.ArgumentParser(description="Compare independent phase 3 branch probes.")
    commands = parser.add_subparsers(dest="command", required=True)
    for name in ("targets", "controls"):
        command = commands.add_parser(name)
        command.add_argument("--rounds", type=Path, nargs="+", required=True)
        command.add_argument("--out", type=Path, required=True)
        if name == "controls":
            command.add_argument("--sample", type=Path, required=True)
    run = commands.add_parser("run")
    run.add_argument("--candidate", choices=CANDIDATE_OPTIONS, required=True)
    run.add_argument("--kind", choices=KINDS, required=True)
    run.add_argument("--list", dest="listing", type=Path, required=True)
    for option in ("--cert-dir", "--tool", "--checker", "--out"):
        run.add_argument(option, type=Path, required=True)
    run.add_argument("--cpu", type=int, required=True)
    run.add_argument("--visits", type=int)
    run.add_argument("--vertices", type=int)
    run.add_argument("--final-certificate", type=int)
    run.add_argument("--checkpoint-vertices", type=int)
    baseline = commands.add_parser("import-baseline")
    for option in ("--round", "--targets", "--out-dir"):
        baseline.add_argument(option, type=Path, required=True)
    summary = commands.add_parser("summarize")
    for option in ("--out-dir", "--targets", "--controls", "--out"):
        summary.add_argument(option, type=Path, required=True)
    summary.add_argument("--controls-excluded", type=Path)

    args = parser.parse_args()
    try:
        if args.command == "targets":
            write_csv(args.out, target_rows(map(read_jsonl, args.rounds)), TARGETS_FIELDS)
        elif args.command == "controls":
            write_controls(args.out, map(read_jsonl, args.rounds), read_listing(args.sample))
        elif args.command == "run":
            values = vars(args).copy()
            values.pop("command")
            listing = values.pop("listing")
            cfg = ProbeConfig(**values)
            integers = ("prior_certificate", "visit_limit", "vertex_limit")
            if cfg.records_checkpoint and cfg.checkpoint_vertices is None:
                integers += ("vertices",)
            run_probes(cfg, read_listing(listing, extra_integers=integers))
        elif args.command == "import-baseline":
            targets = read_listing(args.targets, extra_integers=("prior_certificate",))
            import_baseline(args.round, targets, args.out_dir)
        else:
            write_reports(args)
    except (ValueError, KeyError, TypeError, OSError, csv.Error) as error:
        parser.exit(1, f"phase3: {error}\n")


if __name__ == "__main__":
    main()
