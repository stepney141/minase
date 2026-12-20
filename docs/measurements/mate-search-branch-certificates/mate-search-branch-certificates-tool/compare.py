#!/usr/bin/env python3
import argparse
import csv
import hashlib
import json
import shlex
import subprocess
from collections import Counter
from pathlib import Path


HARD_PLIES = {551, 753, 901, 1079}
DEADLINE = 3256
EASY_COUNT = 50
RECOVERY_COUNT = 30
SETTINGS = {
    "retro": ("retro", ()),
    "retro-short": ("retro", ("--short-depth", "3")),
    "pn": ("pn", ()),
    "pn-closing": ("pn", ("--pn-reply-order", "closing")),
    "pn-short": ("pn", ("--short-depth", "3")),
    "pn-mate-one": ("pn", ("--short-depth", "1", "--short-mates", "close-one")),
    "pn-weak": ("pn", ("--pn-numbers", "weak")),
    "pn-line-hints": ("pn", ("--reply-hints", "line")),
    "pn-checked-hints": ("pn", ("--reply-hints", "checked")),
    "pn-hints": ("pn", ("--reply-hints", "line-and-checked")),
    "pn-weak-hints": ("pn", ("--pn-numbers", "weak", "--reply-hints", "line-and-checked")),
    "pn-sweep": ("pn", ("--pn-stall", "sweep")),
    "pn-weak-sweep": ("pn", ("--pn-numbers", "weak", "--pn-stall", "sweep")),
    "pn-sweep-hints": ("pn", ("--pn-stall", "sweep", "--reply-hints", "line-and-checked")),
    "pn-sweep-hints-closing": (
        "pn", ("--pn-stall", "sweep", "--reply-hints", "line-and-checked", "--pn-reply-order", "closing"),
    ),
}


def audit_rows(audit):
    with (audit / "lower.csv").open(newline="") as stream:
        return sorted(
            (int(row["ply"]), tuple(map(int, row["move"].split(","))), row["excluded_including_first"])
            for row in csv.DictReader(stream)
        )


def spaced(rows, size):
    if len(rows) < size:
        raise ValueError(f"not enough departures to select {size} cases")
    return [rows[index * (len(rows) - 1) // (size - 1)] for index in range(size)]


def recoverable(audit, baseline):
    with baseline.open() as stream:
        final = {id_for(row): row for row in map(json.loads, stream)}
    expected = [(ply, move, guarantee) for ply, move, guarantee in audit_rows(audit) if ply <= DEADLINE]
    if final.keys() != {(ply, encode(move)) for ply, move, _ in expected}:
        raise ValueError("the baseline must contain all audited departures")
    return [
        (ply, move) for ply, move, guarantee in expected
        if guarantee == "inf" and final[(ply, encode(move))]["result"] != "verified"
    ]


def samples(audit):
    rows = audit_rows(audit)
    easy = [(ply, move) for ply, move, limit in rows if ply <= DEADLINE and limit == "inf"]
    unresolved = [
        (ply, move)
        for ply, move, limit in rows
        if limit != "inf" and ply - 1 + int(limit) < DEADLINE
    ]
    with (audit / "unresolved.csv").open(newline="") as stream:
        def square(text):
            file = text.rstrip("一二三四五六七八九十")
            ranks = ("一", "二", "三", "四", "五", "六", "七", "八", "九", "十", "十一", "十二")
            return 12 * (int(file) - 1) + ranks.index(text[len(file):])

        recorded = []
        for row in csv.DictReader(stream):
            mid = row["途中捕獲"]
            recorded.append((int(row["手数"]), (
                square(row["移動元"]), square(row["移動先"]),
                square(mid) if mid else 144, {"無": 0, "有": 1}[row["成り"]],
            )))
    if unresolved != sorted(recorded):
        raise ValueError("the insufficient lower.csv rows differ from unresolved.csv")
    hard = [item for item in unresolved if item[0] in HARD_PLIES]
    if len(easy) < EASY_COUNT or len(hard) != 6 or len(unresolved) != 94:
        raise ValueError("unexpected branch counts in the Matenro audit")
    # Sample the endpoints and equally spaced indexes between them, after sorting by ply and move.
    easy = spaced(easy, EASY_COUNT)
    return {"easy": easy, "hard": hard, "unresolved": unresolved}


def encode(move):
    return ",".join(map(str, move))


def check_inputs(audit, *, certificate):
    checksums = {name: digest for digest, name in (
        line.split() for line in (audit / "SHA256SUMS").read_text().splitlines()
    )}
    names = ["puzzle.txt", "lower.csv", "unresolved.csv"]
    if certificate:
        names.append("defense.bin.gz")
    for name in names:
        with (audit / name).open("rb") as stream:
            if hashlib.file_digest(stream, "sha256").hexdigest() != checksums[name]:
                raise ValueError(f"{name} differs from SHA256SUMS")


def id_for(row):
    return row["ply"], row["move"]


def summarize(rows, expected, experiment, setting, sharing, rss, wall, retry_visits, retry_seconds):
    first = [row for row in rows if row["pass"] == 1]
    retries = [row for row in rows if row["pass"] == 2]
    if list(map(id_for, first)) != [(ply, encode(move)) for ply, move in expected]:
        raise ValueError(f"unexpected first-pass branches: {experiment}/{setting}/{sharing}")
    want_retry = [id_for(row) for row in first if row["result"] != "verified"] if retry_visits else []
    got_retry = list(map(id_for, retries))
    if got_retry != want_retry[:len(got_retry)] or (retry_seconds is None and got_retry != want_retry):
        raise ValueError(f"unexpected second-pass branches: {experiment}/{setting}/{sharing}")
    final = {id_for(row): row for row in rows}
    unresolved = [
        {key: row[key] for key in ("ply", "move", "reason", "stopped_in")}
        for row in final.values() if row["result"] != "verified"
    ]
    vertices = rows[-1]["distinct_verified_vertices"]
    table_bytes = rows[-1]["shared_table_bytes"]
    generation = sum(row["generation_seconds"] for row in rows)
    verification = sum(row["verification_seconds"] for row in rows)
    totals = {
        field: sum(row["visits"][field] for row in rows)
        for field in rows[0]["visits"]
    }
    generation_visits = (
        totals["generation_entries"] + totals.get("reply_order_entries", 0)
        + totals["short_mate_probe_entries"] + totals["propagation_parents"]
    )
    profile = {}
    for stage, visits in (
        ("generation", generation_visits),
        ("verification", totals["verification_entries"]),
    ):
        field = f"{stage}_profile"
        if rows[0][field] is not None:
            profile[stage] = {}
            for name in rows[0][field]:
                ns = sum(row[field][name]["ns"] for row in rows)
                calls = sum(row[field][name]["calls"] for row in rows)
                profile[stage][name] = {
                    "ns": ns,
                    "calls": calls,
                    "ns_per_visit": ns / visits if visits else None,
                }
    return {
        "suite": experiment,
        "setting": setting,
        "sharing": sharing,
        "branches": len(first),
        "attempts": len(rows),
        "retry_branches": len(retries),
        "retry_unattempted": len(want_retry) - len(retries),
        "retry_seconds_limit": retry_seconds,
        "retry_time_s": sum(row["generation_seconds"] + row["verification_seconds"] for row in retries),
        "early_arrival_retries": dict(Counter(
            row["retry_after_early_arrival"]["reason"]
            for row in rows if row["retry_after_early_arrival"] is not None
        )),
        "early_arrival_retry_outcomes": dict(Counter(
            row["reason"] for row in rows if row["retry_after_early_arrival"] is not None
        )),
        "early_terminal_vertices": sum(row["pn_early_terminals"] for row in rows),
        "verified_first_pass": sum(row["result"] == "verified" for row in first),
        "verified": len(final) - len(unresolved),
        "verified_finite": sum(row["reason"] == "finite" for row in final.values()),
        "verified_finite_reached_deadline": sum(
            row["reason"] == "finite" and row["verification_deadline_leaves"] != 0
            for row in final.values()
        ),
        "unresolved": unresolved,
        "reasons": dict(Counter(row["reason"] for row in final.values())),
        "visits": totals,
        "generation_vertices": sum(row["vertices"] for row in rows),
        "verified_vertices_with_multiplicity": sum(
            row["verification_vertices"] for row in final.values() if row["result"] == "verified"
        ),
        "distinct_verified_vertices": vertices,
        "reusable_verified_vertices": rows[-1]["reusable_verified_vertices"],
        "shared_exit_edges": sum(row["verification_shared_exits"] for row in rows),
        "timed_shared_exit_edges": sum(row["verification_timed_shared_exits"] for row in rows),
        "peak_shared_table_bytes": max(row["shared_table_bytes"] for row in rows),
        "peak_reply_hint_table_bytes": max(row.get("reply_hint_table_bytes", 0) for row in rows),
        "peak_campaign_table_bytes": max(
            row["shared_table_bytes"] + row.get("reply_hint_table_bytes", 0) for row in rows
        ),
        "shared_table_bytes_per_distinct_vertex": table_bytes / vertices if vertices else None,
        "peak_estimated_bytes": max(row["peak_estimated_bytes"] for row in rows),
        "peak_rss_kib": rss,
        "generation_s": generation,
        "verification_s": verification,
        "generation_plus_verification_s": generation + verification,
        "wall_s": wall,
        "profile": profile,
    }


def run(args, suite, expected, setting, sharing):
    strategy, extra = SETTINGS[setting]
    name = f"{suite}-{setting}-{sharing}"
    output = args.out / f"{name}.jsonl"
    timing = args.out / f"{name}.time"
    cpu = ["taskset", "-c", str(args.cpu)]
    is_all = suite == "all"
    is_diagnosis = args.experiment == "diagnose"
    visits = args.all_visits if is_all else args.easy_visits if suite == "easy" else args.hard_visits
    argv = [
        "/usr/bin/time", "-f", "%M %e", "-o", str(timing),
        "systemd-run", "--user", "--scope", "--slice=compute.slice",
        "-p", "MemoryMax=16G", "-p", "MemorySwapMax=0", "--", *cpu, str(args.binary),
        "all" if is_all else "diagnose" if is_diagnosis else "batch",
        "--strategy", strategy, "--exit", args.exit_mode, "--frontier", "dfs",
        "--reply-order", "closing", "--sharing", sharing,
        "--early-arrivals", args.early_arrivals, *extra,
    ]
    if is_all:
        argv += ["--finite-window", str(args.finite_window), "--retry-visits", str(args.retry_visits)]
        if args.retry_seconds is not None:
            argv += ["--retry-seconds", str(args.retry_seconds)]
    argv += [str(args.audit / "puzzle.txt"), str(visits), str(args.vertices)]
    if not is_all:
        argv += [token for ply, move in expected for token in (str(ply), encode(move))]
    if is_diagnosis:
        unzip = [*cpu, "gzip", "-dc", str(args.audit / "defense.bin.gz")]
        command = f"set -o pipefail\n{shlex.join(unzip)} | {shlex.join(argv)}\n"
    else:
        command = f"{shlex.join(argv)}\n"
    (args.out / f"{name}.command.sh").write_text(
        f"{command.rstrip()} > {shlex.quote(str(output))} "
        f"2> {shlex.quote(str(args.out / f'{name}.stderr'))}\n"
    )
    with output.open("x") as stream, (args.out / f"{name}.stderr").open("x") as errors:
        if is_diagnosis:
            with subprocess.Popen(unzip, stdout=subprocess.PIPE) as source:
                with source.stdout:
                    subprocess.run(argv, stdin=source.stdout, stdout=stream, stderr=errors, check=True)
                if source.wait() != 0:
                    raise RuntimeError("gzip failed decoding the audit")
        else:
            subprocess.run(argv, stdout=stream, stderr=errors, check=True)
    with output.open() as stream:
        rows = list(map(json.loads, stream))
    rss, wall = timing.read_text().split()
    summary = summarize(
        rows, expected, suite, setting, sharing, int(rss), float(wall),
        args.retry_visits if is_all else None, args.retry_seconds,
    )
    summary["visit_limit"] = visits
    summary["vertex_limit"] = args.vertices
    summary["cpu"] = args.cpu
    summary["exit_mode"] = args.exit_mode
    summary["early_arrivals"] = args.early_arrivals
    summary["cgroup_memory_max_mib"] = 16 * 1024
    if is_diagnosis:
        summary["audit"] = {
            field: sum(row["audit"][field] for row in rows)
            for field in (
                "reference_vertices", "reference_replies", "distinct_reference_reply_positions_visited",
                "matched_choices", "different_choices", "choices_outside_reference",
            )
        }
    return summary


def main():
    parser = argparse.ArgumentParser(
        description="Diagnose the audit sample, compare generators, or run all departures twice"
    )
    parser.add_argument("binary", type=lambda value: Path(value).resolve(strict=True), help="path to branch-certificates")
    parser.add_argument("audit", type=lambda value: Path(value).resolve(strict=True))
    parser.add_argument("out", type=lambda value: Path(value).resolve(), help="new output directory")
    parser.add_argument("--cpu", type=int, required=True)
    parser.add_argument("--experiment", choices=("diagnose", "sample", "all"), required=True)
    parser.add_argument("--setting", choices=SETTINGS, action="append")
    parser.add_argument("--suite", choices=("easy", "hard", "recovery", "recoverable"), action="append")
    parser.add_argument("--baseline", type=lambda value: Path(value).resolve(strict=True),
                        help="full baseline JSONL for the recovery sample")
    parser.add_argument("--sharing", choices=("off", "count", "exits"), action="append")
    parser.add_argument("--exit-mode", choices=("prefix", "timed"), default="prefix")
    parser.add_argument("--early-arrivals", choices=("expand", "line", "line-and-shared"), default="expand")
    parser.add_argument("--easy-visits", type=int, default=200_000)
    parser.add_argument("--hard-visits", type=int, default=20_000_000)
    parser.add_argument("--all-visits", type=int, default=2_000_000)
    parser.add_argument("--retry-visits", type=int, default=20_000_000)
    parser.add_argument("--retry-seconds", type=int)
    parser.add_argument("--vertices", type=int)
    parser.add_argument("--finite-window", type=int, default=12)
    args = parser.parse_args()
    if args.vertices is None:
        args.vertices = 6_000_000 if args.experiment == "all" else 3_000_000
    if min(args.easy_visits, args.hard_visits, args.all_visits, args.vertices) <= 0:
        parser.error("visit and vertex limits must be positive")
    if args.retry_visits <= args.all_visits or args.finite_window < 0:
        parser.error("retry-visits must exceed all-visits; finite-window cannot be negative")
    if args.cpu < 0:
        parser.error("cpu must be a logical CPU number")
    if args.retry_seconds is not None and (args.experiment != "all" or args.retry_seconds <= 0):
        parser.error("retry-seconds must be positive and is only used for the all experiment")
    if args.experiment == "all" and (not args.setting or len(args.setting) != 1):
        parser.error("all requires one --setting chosen from the sample comparison")
    if args.experiment == "all" and args.suite:
        parser.error("--suite applies only to the sample and diagnose experiments")
    if bool({"recovery", "recoverable"}.intersection(args.suite or ())) != (args.baseline is not None):
        parser.error("recovery and recoverable require --baseline, and only those suites use it")
    if "recoverable" in (args.suite or ()) and args.experiment != "diagnose":
        parser.error("recoverable is the full diagnostic cohort; use recovery for timed comparisons")
    if args.experiment == "diagnose" and (args.sharing or args.early_arrivals != "expand"):
        parser.error("audit diagnosis uses independent branches without early-arrival exclusions")
    if args.early_arrivals != "expand" and (
        args.exit_mode != "timed" or not args.setting or any(SETTINGS[name][0] != "pn" for name in args.setting)
    ):
        parser.error("early-arrival exclusions require timed proof-number generation")
    if args.early_arrivals == "line-and-shared" and args.sharing != ["exits"]:
        parser.error("line-and-shared requires --sharing exits")
    for selection in (args.setting, args.suite, args.sharing):
        if selection and len(set(selection)) != len(selection):
            parser.error("duplicate experiment setting, suite, or sharing mode")

    check_inputs(args.audit, certificate=args.experiment == "diagnose")
    if args.experiment == "all":
        expected = [(ply, move) for ply, move, _ in audit_rows(args.audit) if ply <= DEADLINE]
        if len(expected) != 4678 or len(set(expected)) != len(expected):
            raise ValueError("unexpected full departure set in the reference audit")
        work = (("all", expected, args.setting[0], sharing) for sharing in args.sharing or ("count", "exits"))
    else:
        selected = samples(args.audit)
        if args.baseline is not None:
            selected["recoverable"] = recoverable(args.audit, args.baseline)
            selected["recovery"] = spaced(selected["recoverable"], RECOVERY_COUNT)
        suites, settings = (
            (("easy",), ("retro",)) if args.experiment == "diagnose" else
            (("easy", "hard"), ("retro", "retro-short", "pn", "pn-short", "pn-mate-one"))
        )
        work = (
            (suite, selected[suite], setting, sharing)
            for suite in args.suite or suites
            for setting in args.setting or settings
            for sharing in args.sharing or ("off",)
        )
    args.out.mkdir()
    with (args.out / "summary.jsonl").open("x") as output, (args.out / "summary.tsv").open("x", newline="") as table:
        writer = csv.writer(table, delimiter="\t")
        writer.writerow((
            "suite", "setting", "sharing", "verified", "finite", "unresolved", "visits",
            "generation_vertices", "verified_vertices_with_multiplicity", "distinct_verified_vertices",
            "generation_s", "verification_s", "peak_shared_table_bytes", "peak_rss_kib",
        ))
        for suite, expected, setting, sharing in work:
            summary = run(args, suite, expected, setting, sharing)
            print(json.dumps(summary), file=output, flush=True)
            writer.writerow((
                suite, setting, sharing, summary["verified"], summary["verified_finite"],
                len(summary["unresolved"]), summary["visits"]["total"], summary["generation_vertices"],
                summary["verified_vertices_with_multiplicity"], summary["distinct_verified_vertices"],
                summary["generation_s"], summary["verification_s"],
                summary["peak_shared_table_bytes"], summary["peak_rss_kib"],
            ))
            table.flush()
            unresolved = Counter(row["ply"] for row in summary["unresolved"])
            with (args.out / f"{suite}-{setting}-{sharing}.unresolved-by-ply.tsv").open("x") as stream:
                print("ply\tdepartures", file=stream)
                for ply, count in sorted(unresolved.items()):
                    print(f"{ply}\t{count}", file=stream)
            print(f"{suite} {setting} {sharing}: {summary['verified']}/{summary['branches']}", flush=True)


if __name__ == "__main__":
    main()
