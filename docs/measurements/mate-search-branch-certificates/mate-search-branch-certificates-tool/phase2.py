#!/usr/bin/env python3
"""Measure lower-bound proofs for previously verified JCSA lines."""

import argparse
from collections import Counter
from concurrent.futures import ThreadPoolExecutor
import csv
import json
from pathlib import Path
from queue import SimpleQueue
import shlex
import subprocess
import tempfile


SETTINGS = [
    "--strategy", "pn", "--exit", "timed", "--reply-order", "closing",
    "--sharing", "exits", "--early-arrivals", "expand", "--pn-stall", "sweep",
    "--reply-hints", "line-and-checked",
]
GROUPS = {"long": "ns", "tail": "tail", "classical": "m", "matenro": "ms"}
VARIANTS = {
    "window": ["--frontier", "dfs", "--finite-window", "12"],
    "retry": ["--frontier", "dfs", "--finite-window", "12", "--finite-after-win", "on"],
    "bfs": ["--frontier", "bfs", "--finite-window", "12"],
    "bfs-retry": ["--frontier", "bfs", "--finite-window", "12", "--finite-after-win", "on"],
    "finite": ["--frontier", "bfs", "--finite-window", "8192"],
}


def csv_rows(path):
    with path.open(newline="", encoding="utf-8") as f:
        return {row["id"]: row for row in csv.DictReader(f)}


def read_jsonl(path, *, partial=False):
    with path.open(encoding="utf-8") as f:
        return [json.loads(line) for line in f if not partial or line.endswith("\n")]


def write_json(path, value):
    tmp = path.with_suffix(path.suffix + ".tmp")
    tmp.write_text(json.dumps(value, indent=2, ensure_ascii=False) + "\n", encoding="utf-8")
    tmp.replace(path)


def load_group(data, group):
    cond = GROUPS[group]
    stem = data / "out" / f"base-cond-{cond}"
    baseline = csv_rows(stem.with_suffix(".csv"))
    if group == "classical":
        source = data.parent / "go-mate-vs-fmcs-aligned-conditions" / "problems.csv"
        positions = csv_rows(source)
    elif group == "matenro":
        row = json.loads((data / "inputs" / "matenro.json").read_text(encoding="utf-8"))
        positions = {"matenro": row}
    else:
        positions = csv_rows(data / "inputs" / f"{group}_problems.csv")
    records = json.loads(stem.with_suffix(".json").read_text(encoding="utf-8"))["records"]
    for record in records:
        if not record["moves"]:
            if group == "long" and record["shortest"] is None:
                continue
            raise ValueError(f"{record['id']}: baseline returned no line")
        problem = record["id"]
        row = positions[problem]
        stages = [s for s in record["stages"] if s["name"] in {"exists", "upper"}]
        upper = len(record["moves"])
        if (not record["replay_verified"] or record["rules"] != "JCSA"
                or record["shortest"]["plies"] != upper or stages[-1]["plies"] != upper):
            raise ValueError(f"{problem}: expected a verified JCSA line of {upper} plies")
        if group == "classical" and record["shortest"]["line"] != "restored":
            raise ValueError(f"{problem}: baseline did not restore the main line")
        # The phase 0 CSV has cumulative stage totals; upper updates are in the stage stream.
        exact = baseline[problem]
        lower = None
        if exact["stage_shortest_plies"] == str(upper):
            reached = stages[-1]
            lower = {
                "visits": int(exact["stage_shortest_visits"]) - reached["visits"],
                "time_us": int(exact["stage_shortest_time_us"]) - reached["time_us"],
            }
        yield (group, problem, row.get("diagram", problem), row["sfen"], record["moves"], lower)


def branch_id(row):
    return row["ply"], row["move"]


def read_timing(path):
    lines = path.read_text(encoding="utf-8").splitlines()
    if not lines:
        return None, None
    rss, wall = lines[-1].split()
    return int(rss), float(wall)


def summarize(rows, departures, rss, wall, *, partial=False):
    first = [row for row in rows if row["pass"] == 1]
    retry = [row for row in rows if row["pass"] == 2]
    unattempted = len(departures) - len(first)
    if (rows != first + retry or list(map(branch_id, first)) != list(map(branch_id, departures[:len(first)]))
            or unattempted and (retry or not partial)):
        raise ValueError("unexpected or missing first-pass departures")
    want_retry = [branch_id(row) for row in first if row["result"] != "verified"]
    if list(map(branch_id, retry)) != want_retry[:len(retry)]:
        raise ValueError("retry departures are not an ordered prefix of the unresolved ones")
    final = {branch_id(row): row for row in rows}
    verified = [row for row in final.values() if row["result"] == "verified"]
    unresolved = [
        {key: row[key] for key in ("ply", "move", "reason", "stopped_in")}
        for row in final.values() if row["result"] != "verified"
    ]
    graph_win = {branch_id(row) for row in rows if (
        row["generation_end"] == "attacker_wins_in_graph" or row["retry_after_graph_win"] is not None
    )}
    bounded_win = {branch_id(row) for row in rows if row["generation_end"] == "attacker_wins_in_bounded_graph"}
    return {
        "branches": len(departures),
        "first_pass_unattempted": unattempted,
        "verified_first_pass": sum(row["result"] == "verified" for row in first),
        "verified": len(verified),
        "verified_reasons": Counter(row["reason"] for row in verified),
        "finite": sum(row["reason"] == "finite" for row in verified),
        "finite_reached_deadline": sum(row["verification_deadline_leaves"] != 0 for row in verified),
        "graph_win": len(graph_win),
        "graph_win_outcomes": Counter(row["reason"] for key, row in final.items() if key in graph_win),
        "bounded_win": len(bounded_win),
        "unresolved": unresolved,
        "unresolved_reasons": Counter(row["reason"] for row in unresolved),
        "retry_branches": len(retry),
        "retry_seconds": sum(row["generation_seconds"] + row["verification_seconds"] for row in retry),
        "retry_unattempted": len(want_retry) - len(retry),
        "generation_seconds": sum(row["generation_seconds"] for row in rows),
        "verification_seconds": sum(row["verification_seconds"] for row in rows),
        "generation_visits": sum(row["visits"]["total"] - row["visits"]["verification_entries"] for row in rows),
        "verification_visits": sum(row["visits"]["verification_entries"] for row in rows),
        "generation_vertices_with_multiplicity": sum(row["vertices"] for row in rows),
        "distinct_verified_vertices": rows[-1]["distinct_verified_vertices"] if rows else 0,
        "peak_rss_kib": rss,
        "wall_seconds": wall,
    }


def run(args, cpu, item):
    group, problem, name, sfen, moves, baseline = item
    folder = args.out / args.variant / group
    folder.mkdir(parents=True, exist_ok=True)
    scratch = args.data / "work" / "phase2-proto-inputs" / args.variant / group
    scratch.mkdir(parents=True, exist_ok=True)
    line = scratch / f"{problem}.usi"
    with tempfile.NamedTemporaryFile(mode="w", dir=scratch, encoding="utf-8", delete=False) as f:
        f.write(sfen + "\n" + " ".join(moves) + "\n")
    Path(f.name).replace(line)
    prefix = ["systemd-run", "--user", "--scope", "--slice=compute.slice",
              "-p", "MemoryMax=16G", "-p", "MemorySwapMax=0", "--", "taskset", "-c", str(cpu)]
    command = [str(args.binary), "all", "--input", "usi", *SETTINGS, *VARIANTS[args.variant],
               "--retry-visits", str(args.retry_visits), "--retry-seconds", str(args.retry_seconds),
               str(line), str(args.first_visits), str(args.vertices)]
    stem = folder / problem
    timing = stem.with_suffix(".time")
    output = stem.with_suffix(".jsonl")
    errors = stem.with_suffix(".stderr")
    listing = stem.with_suffix(".departures.jsonl")
    list_cmd = [*prefix, str(args.binary), "list", "--input", "usi", str(line)]
    run_cmd = ["/usr/bin/time", "-f", "%M %e", "-o", str(timing), *prefix, *command]
    with stem.with_suffix(".command.sh").open("x", encoding="utf-8") as f:
        f.write("#!/usr/bin/env bash\nset -euo pipefail\n")
        f.write(f"{shlex.join(list_cmd)} > {shlex.quote(str(listing))}\n")
        f.write(f"{shlex.join(run_cmd)} > {shlex.quote(str(output))} 2> {shlex.quote(str(errors))}\n")
    with listing.open("x", encoding="utf-8") as f:
        subprocess.run(list_cmd, stdout=f, check=True)
    with output.open("x", encoding="utf-8") as f, errors.open("x", encoding="utf-8") as err:
        process = subprocess.run(run_cmd, stdout=f, stderr=err)
    rss, wall = read_timing(timing)
    failed = process.returncode != 0
    if not failed and rss is None:
        raise ValueError(f"{problem}: GNU time did not report maximum RSS")
    summary = summarize(read_jsonl(output, partial=failed), read_jsonl(listing),
                        rss, wall, partial=failed)
    summary.update(id=problem, name=name, group=group, upper=len(moves), cpu=cpu, variant=args.variant,
                   vertex_limit=args.vertices, cgroup_memory_max_mib=16 * 1024,
                   run_status="failed" if failed else "complete")
    summary["baseline_lower"] = baseline if not (failed or summary["unresolved"]) else None
    write_json(stem.with_suffix(".summary.json"), summary)
    process.check_returncode()
    print(f"{args.variant}/{group}/{problem}: {summary['verified']}/{summary['branches']}", flush=True)


def table(args):
    summaries = []
    groups = args.group or list(GROUPS)
    root = args.out / args.variant
    for group in groups:
        folder = root / group
        # Include flushed work without a final record, but keep it out of completed counts.
        for _, problem, name, _, moves, _ in load_group(args.data, group):
            if args.problem and problem not in args.problem:
                continue
            stem = folder / problem
            complete = stem.with_suffix(".summary.json")
            output = stem.with_suffix(".jsonl")
            if complete.exists():
                row = json.loads(complete.read_text(encoding="utf-8"))
                row.setdefault("run_status", "complete")
                row.setdefault("first_pass_unattempted", 0)
            elif output.exists():
                expected = read_jsonl(stem.with_suffix(".departures.jsonl"))
                time_log = stem.with_suffix(".time")
                rss, wall = read_timing(time_log) if time_log.is_file() else (None, None)
                row = summarize(read_jsonl(output, partial=True), expected, rss, wall, partial=True)
                row.update(run_status="no_final_record", baseline_lower=None)
            else:
                row = {}
                row.update(run_status="not_started", baseline_lower=None)
            row.update(id=problem, name=name, group=group, upper=len(moves))
            summaries.append(row)
    fields = ["id", "name", "upper", "cpu", "run_status", "branches", "first_pass_unattempted",
              "verified", "proved_shortest", "verified_reasons", "finite", "finite_reached_deadline",
              "unresolved", "unresolved_plies", "unresolved_reasons",
              "graph_win", "graph_win_outcomes", "bounded_win", "retry_branches", "retry_unattempted", "retry_seconds",
              "generation_plus_verification_s", "generation_plus_verification_visits",
              "generation_vertices_with_multiplicity", "distinct_verified_vertices", "peak_rss_kib",
              "base_lower_visits", "base_lower_seconds",
              "vertex_limit", "address_limit_mib"]
    with (root / "summary.tsv").open("w", newline="", encoding="utf-8") as f:
        writer = csv.DictWriter(f, fields, delimiter="\t", extrasaction="ignore")
        writer.writeheader()
        for row in summaries:
            if row["group"] == "classical":
                continue
            if row["run_status"] == "not_started":
                writer.writerow(row)
                continue
            base = row["baseline_lower"]
            writer.writerow(row | {
                "proved_shortest": row["run_status"] == "complete" and not row["unresolved"],
                "unresolved": len(row["unresolved"]),
                "unresolved_plies": ",".join(map(str, sorted({x["ply"] for x in row["unresolved"]}))),
                "generation_plus_verification_s": row["generation_seconds"] + row["verification_seconds"],
                "generation_plus_verification_visits": row["generation_visits"] + row["verification_visits"],
                "base_lower_visits": base["visits"] if base is not None else None,
                "base_lower_seconds": base["time_us"] / 1e6 if base is not None else None,
            })
    all_classical = [row for row in summaries if row["group"] == "classical"]
    if all_classical:
        classical = [row for row in all_classical if row["run_status"] == "complete"]
        complete = [row for row in classical if not row["unresolved"]]
        base = [row for row in complete if row["baseline_lower"] is not None]
        graph_win_outcomes = Counter()
        for row in classical:
            graph_win_outcomes.update(row["graph_win_outcomes"])
        write_json(root / "classical-summary.json", {
            "selected_problems": len(all_classical),
            "measured_problems": len(classical),
            "without_complete_run": {row["id"]: row["run_status"] for row in all_classical
                                     if row["run_status"] != "complete"},
            "proved_shortest": len(complete),
            "generation_plus_verification_seconds": sum(row["generation_seconds"] + row["verification_seconds"] for row in classical),
            "same_shortest_comparison": {
                "problems": len(base),
                "trial_visits": sum(row["generation_visits"] + row["verification_visits"] for row in base),
                "trial_seconds": sum(row["generation_seconds"] + row["verification_seconds"] for row in base),
                "baseline_visits": sum(row["baseline_lower"]["visits"] for row in base),
                "baseline_seconds": sum(row["baseline_lower"]["time_us"] for row in base) / 1e6,
            },
            "remaining": {row["id"]: row["unresolved"] for row in classical if row["unresolved"]},
            "branches": sum(row["branches"] for row in classical),
            "verified": sum(row["verified"] for row in classical),
            "finite": sum(row["finite"] for row in classical),
            "finite_reached_deadline": sum(row["finite_reached_deadline"] for row in classical),
            "graph_win": sum(row["graph_win"] for row in classical),
            "graph_win_outcomes": graph_win_outcomes,
            "bounded_win": sum(row["bounded_win"] for row in classical),
            "unresolved_reasons": Counter(branch["reason"] for row in classical for branch in row["unresolved"]),
            "peak_rss_kib": max((row["peak_rss_kib"] for row in classical), default=None),
        })


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("data", type=Path)
    p.add_argument("binary", type=Path, help="path to branch-certificates")
    p.add_argument("out", type=Path)
    p.add_argument("--group", choices=GROUPS, action="append")
    p.add_argument("--problem", action="append")
    p.add_argument("--variant", choices=VARIANTS, default="window")
    p.add_argument("--cores", default="12,13,14,15")
    p.add_argument("--first-visits", type=int, default=2_000_000)
    p.add_argument("--retry-visits", type=int, default=20_000_000)
    p.add_argument("--retry-seconds", type=int, default=1800)
    p.add_argument("--vertices", type=int, default=6_000_000)
    p.add_argument("--summarize", action="store_true")
    args = p.parse_args()
    if args.summarize:
        table(args)
        return
    try:
        cpus = [int(cpu) for cpu in args.cores.split(",")]
    except ValueError:
        p.error("cores must be a comma-separated list of logical CPU numbers")
    if min(cpus) < 0 or len(set(cpus)) != len(cpus):
        p.error("cores must be distinct logical CPU numbers")
    if (not 0 < args.first_visits < args.retry_visits or not 0 < args.retry_seconds <= 1800
            or args.vertices <= 0):
        p.error("invalid visit, time, or vertex limit")
    selected = [item for group in (args.group or list(GROUPS)) for item in load_group(args.data, group)
                if not args.problem or item[1] in args.problem]
    if not selected or args.problem and not set(args.problem) <= {item[1] for item in selected}:
        p.error("unknown or empty problem selection")
    jobs = SimpleQueue()
    for item in sorted(selected, key=lambda item: len(item[4]) if item[0] == "classical" else 0):
        jobs.put(item)
    for _ in cpus:
        jobs.put(None)

    def work(cpu):
        failures = []
        while (item := jobs.get()) is not None:
            try:
                run(args, cpu, item)
            except (OSError, ValueError, subprocess.CalledProcessError) as err:
                failures.append(f"{item[0]}/{item[1]}: {err}")
                print(failures[-1], flush=True)
        return failures

    with ThreadPoolExecutor(max_workers=len(cpus)) as pool:
        failures = [failure for lane in pool.map(work, cpus) for failure in lane]
    if failures:
        raise SystemExit(f"{len(failures)} problems failed to run or produce complete records")


if __name__ == "__main__":
    main()
