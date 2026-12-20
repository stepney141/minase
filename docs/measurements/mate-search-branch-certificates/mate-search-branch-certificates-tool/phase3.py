#!/usr/bin/env python3
import argparse
from collections import Counter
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
MEMORY_CANDIDATES = ("segmented", "packed", "regenerate")
STAGE1_CANDIDATES = tuple(f"{name}-stage1" for name in MEMORY_CANDIDATES)
CANDIDATE_OPTIONS = {
    "baseline": (),
    "reply-order": ("--pn-reply-order", "closing"),
    "line-reach": ("--witness-rule", "line-reach"),
    "line-reach-baseline": ("--witness-rule", "ply"),
    "segmented": ("--arrays", "segmented"),
    "packed": ("--keys", "packed"),
    "regenerate": ("--untried-replies", "regenerate"),
}
CANDIDATE_OPTIONS["combined"] = tuple(
    option for name in MEMORY_CANDIDATES for option in CANDIDATE_OPTIONS[name]
)
CANDIDATE_OPTIONS.update((f"{name}-stage1", CANDIDATE_OPTIONS[name]) for name in MEMORY_CANDIDATES)
LINE_REACH = ("line-reach", "line-reach-baseline")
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
class CollationConfig:
    dump_dir: Path
    collator: Path
    public: Path
    public_sha256: str
    puzzle: Path

    def __post_init__(self):
        if len(self.public_sha256) != 64 or len(bytes.fromhex(self.public_sha256)) != 32:
            raise ValueError("--public-sha256 must contain 64 hexadecimal digits")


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
    collation: CollationConfig | None = None

    @property
    def records_checkpoint(self):
        return self.kind == "targets" and self.candidate in (
            "baseline", "combined", *MEMORY_CANDIDATES, *STAGE1_CANDIDATES,
        )

    def __post_init__(self):
        if self.cpu < 0:
            raise ValueError("--cpu must be a logical CPU number")
        if self.checkpoint_vertices is not None and self.checkpoint_vertices <= 0:
            raise ValueError("--checkpoint-vertices must be positive")
        if self.collation is not None and self.kind != "targets":
            raise ValueError("collation is only for targets")
        if self.candidate in STAGE1_CANDIDATES and self.kind != "targets":
            raise ValueError("stage 1 runs are only for targets")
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


def branch_filename(key):
    ply, move = key
    fields = move.split(",")
    if len(fields) != 4 or any(not part.isascii() or not part.isdecimal() for part in fields):
        raise ValueError(f"invalid move for dump filename: {move}")
    return f"{ply}-{'_'.join(fields)}"


def probe_arguments(cfg, row, *, dump=None):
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
    if dump is not None:
        options.extend(("--dump", str(dump)))
    if upto < 0 or visits <= 0 or vertices <= 0:
        raise ValueError(f"invalid snapshot or budget for {branch_id(row)}")
    return [
        str(cfg.tool.resolve()), "probe", "--cert-dir", str(cfg.cert_dir.resolve()),
        "--checker", str(cfg.checker.resolve()), "--upto", str(upto), "--ply", str(ply), "--move", move,
        *COMMON_OPTIONS, *options, str(visits), str(vertices),
    ]


def launch_process(command):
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


def measured_run(out, cpu, arguments, launch, *, isolate):
    command = [
        "systemd-run", "--user", "--wait", "--pipe", "--collect", "--quiet", "--slice=compute.slice",
        "-p", "MemoryMax=16G", "-p", "MemorySwapMax=0",
    ]
    if isolate:
        command.extend(("-p", f"InaccessiblePaths={AUDITS}"))
    with NamedTemporaryFile(dir=out) as timing:
        command.extend((
            f"--working-directory={out}", "--setenv=LC_ALL=C", "--",
            "/usr/bin/time", "-v", "-o", timing.name, "taskset", "-c", str(cpu), *arguments,
        ))
        process = launch(command)
        fields = time_fields(Path(timing.name))
    return process, {
        "command": command, "returncode": process.returncode,
        "elapsed_seconds": fields.get("elapsed_seconds"), "max_rss_kib": fields.get("max_rss_kib"),
        "stderr": process.stderr,
    }


def check_execution(event, label):
    if event["returncode"]:
        raise ValueError(f"{label} exited {event['returncode']}: {event['stderr'].strip()}")
    if event["elapsed_seconds"] is None or event["max_rss_kib"] is None:
        raise ValueError(f"{label} did not report GNU time measurements")


def collation_paths(out, candidate):
    return out / f"{candidate}.collation", out / f"{candidate}.collation.commands.jsonl"


def collate_branch(cfg, out, key, dump, launch):
    collation = cfg.collation
    folder, log = collation_paths(out, cfg.candidate)
    ply, move = key
    arguments = [
        str(collation.collator.resolve()), "--puzzle", str(collation.puzzle.resolve()),
        "--public", str(collation.public.resolve()), "--public-sha256", collation.public_sha256,
        "--dump", str(dump), "--ply", str(ply), "--move", move,
    ]
    folder.mkdir(exist_ok=True)
    path = folder / f"{branch_filename(key)}.json"
    with path.open("x", encoding="utf-8") as output:
        process, event = measured_run(out, cfg.cpu, arguments, launch, isolate=False)
        output.write(process.stdout)
    with log.open("a", encoding="utf-8") as commands:
        write_line(commands, {**departure(key), **event})
    dump.unlink()
    check_execution(event, f"{cfg.candidate} collation {key}")


def check_collation_resume(cfg, out, branches, completed):
    pending = [
        key for key, row in completed.items()
        if key in branches and row["result"] == "unresolved"
        and (cfg.collation is not None or row.get("dump_requested") is True)
    ]
    if not pending:
        return
    folder, log = collation_paths(out, cfg.candidate)
    statuses = {branch_id(row): row["returncode"] for row in read_jsonl(log)} if log.exists() else {}
    for key in pending:
        path = folder / f"{branch_filename(key)}.json"
        if not path.is_file():
            raise ValueError(f"missing collation for completed branch {key}: {path}")
        if statuses.get(key) != 0:
            raise ValueError(f"collation did not complete successfully for branch {key}: {path}")


def run_probes(cfg, listing, *, launch=launch_process, collate=launch_process):
    branches = indexed(listing)
    out = cfg.out.resolve()
    out.mkdir(parents=True, exist_ok=True)
    stem = f"{cfg.candidate}.{cfg.kind}"
    path = out / f"{stem}.jsonl"
    completed = read_results(path)
    check_collation_resume(cfg, out, branches, completed)
    dump_dir = cfg.collation.dump_dir.resolve() if cfg.collation is not None else None
    if dump_dir is not None:
        dump_dir.mkdir(parents=True, exist_ok=True)
    with path.open("a", encoding="utf-8") as results, (out / f"{stem}.commands.jsonl").open(
        "a", encoding="utf-8"
    ) as commands:
        for key, entry in branches.items():
            if key in completed:
                continue
            dump = dump_dir / f"{branch_filename(key)}.dump" if dump_dir is not None else None
            arguments = probe_arguments(cfg, entry, dump=dump)
            process, event = measured_run(out, cfg.cpu, arguments, launch, isolate=True)
            if dump is not None:
                event["dump_bytes"] = dump.stat().st_size if dump.is_file() else None
            write_line(commands, {**departure(key), **event})
            check_execution(event, f"{stem} probe {key}")
            row = json.loads(process.stdout)
            if branch_id(row) != key:
                raise ValueError(f"probe reported {branch_id(row)} for requested branch {key}")
            validate_result(row)
            row["elapsed_seconds"] = event["elapsed_seconds"]
            if dump is not None:
                if event["dump_bytes"] is None:
                    raise ValueError(f"probe did not write the dump for branch {key}: {dump}")
                row["dump_requested"] = True
            write_line(results, row)
            if dump is not None:
                if row["result"] == "verified":
                    dump.unlink()
                else:
                    collate_branch(cfg, out, key, dump, collate)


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
    stage1 = outcomes(logs, f"{name}-stage1", "targets")
    baseline = outcomes(logs, "baseline", "targets")
    combined = outcomes(logs, "combined", "targets")
    missing = set()
    single = inferred = 0
    new, needs_single, missing_runs = [], [], []
    not_reached, mismatched, not_reduced = [], [], []
    for key in targets:
        candidate = results.get(key)
        if candidate is not None:
            single += 1
            if candidate["result"] == "verified":
                new.append(departure(key))
        elif key not in combined:
            missing.add(key)
            missing_runs.append(departure(key))
        elif combined[key]["result"] == "verified":
            needs_single.append(departure(key))
        else:
            inferred += 1

        observed = stage1.get(key, candidate)
        if observed is None or key not in baseline:
            missing.add(key)
            continue
        actual, expected = observed["checkpoint"], baseline[key]["checkpoint"]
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
    elif needs_single:
        decision, reason = "保留", "needs_single"
    elif any(failures.values()):
        decision, reason = "不採用", next(code for code, branches in failures.items() if branches)
    elif not new:
        decision, reason = "不採用", "no_new_verified"
    else:
        decision, reason = "採用", None
    return {
        "decision": decision, "decision_reason": reason, "missing_targets": len(missing),
        "new_verified": counted(new), **failures,
        "stage2": {
            "single": single, "inferred_from_combined": inferred,
            "needs_single": counted(needs_single), "missing_runs": counted(missing_runs),
        },
    }


def summarize(targets, controls, logs, *, controls_excluded=0):
    cohorts = {group: [] for group in CLASSES}
    for key, row in indexed(targets).items():
        cohorts[row["class"]].append(key)
    sample = indexed(controls)
    combined = outcomes(logs, "combined", "targets")
    joined = [combined[key] for keys in cohorts.values() for key in keys if key in combined]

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
        "combined": {
            "verified": sum(row["result"] == "verified" for row in joined),
            "stop_reasons": dict(Counter(row["reason"] for row in joined if row["result"] == "unresolved")),
            "min_vertices": min((row["vertices"] for row in joined), default=None),
            "max_vertices": max((row["vertices"] for row in joined), default=None),
        },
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


COLLATION_COLUMNS = {
    "ply": ("branch", "ply"),
    "move": ("branch", "move"),
    "comparison_established": ("comparison_established",),
    "reason_code": ("reason", "code"),
    "public_vertices": ("public", "vertices"),
    "public_replies": ("public", "replies"),
    "public_horizon": ("public", "horizon_after_departure"),
    "required_horizon": ("public", "required_horizon_after_departure"),
    "checksum_matched": ("public", "checksum_matched"),
    "legal_replies": ("public", "legal_replies"),
    "all_attacks_covered": ("public", "all_attacks_covered"),
    "opened_comparable": ("opened_replies", "comparable"),
    "opened": ("opened_replies", "opened"),
    "opened_fraction": ("opened_replies", "fraction"),
    "first_unopened_ply": ("opened_replies", "first_unopened", "public_ply"),
    "generated": ("vertices", "generated"),
    "outside_public_set": ("vertices", "outside_public_set"),
    "behind_losing_replies": ("vertices", "behind_losing_replies"),
    "exits_both": ("exits", "both"),
    "exits_generated_only": ("exits", "generated_only"),
    "exits_public_only": ("exits", "public_only"),
    "arrival_same": ("earliest_arrival", "same"),
    "arrival_earlier": ("earliest_arrival", "earlier"),
    "arrival_later": ("earliest_arrival", "later"),
    "closed_public_policy": ("closed_set", "public_policy"),
    "closed_any_policy": ("closed_set", "any_policy"),
    "observations": ("observations",),
}


def collation_value(value, path):
    for key in path:
        if value is None:
            return None
        if not isinstance(value, dict):
            raise ValueError(f"expected a JSON object for collation field {'.'.join(path)}")
        value = value.get(key)
    return value


def collation_reports(out):
    for group in CANDIDATE_OPTIONS:
        folder, _ = collation_paths(out, group)
        for path in sorted(folder.glob("*.json")):
            data = json.loads(path.read_text(encoding="utf-8"))
            record = {name: collation_value(data, fields) for name, fields in COLLATION_COLUMNS.items()}
            if record["observations"] is not None:
                record["observations"] = json.dumps(record["observations"], ensure_ascii=False)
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
    write_csv(args.out_dir / "collation.csv", collation_reports(args.out_dir), COLLATION_COLUMNS)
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
    for option in ("--dump-dir", "--collator", "--public", "--puzzle"):
        run.add_argument(option, type=Path)
    run.add_argument("--public-sha256")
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
            collator = {name: values.pop(name) for name in CollationConfig.__dataclass_fields__}
            if any(value is not None for value in collator.values()):
                if any(value is None for value in collator.values()):
                    raise ValueError(
                        "--dump-dir, --collator, --public, --public-sha256 and --puzzle must be specified together"
                    )
                values["collation"] = CollationConfig(**collator)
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
