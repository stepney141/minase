#!/usr/bin/env python3
import argparse
import csv
from dataclasses import dataclass, replace
import json
import os
from pathlib import Path
import subprocess
import sys
from tempfile import NamedTemporaryFile


WINDOW = 12
VERTICES = 6_000_000
MEMORY_BUDGET_MIB = 14 * 1024
HASH_MIB = 1024
FIRST_VISITS, FULL_VISITS, B2_VISITS, C18_VISITS = 2_000_000, 20_000_000, 2_000_000, 18_000_000
TRIAL_VISITS = {"A": FULL_VISITS, "B": FULL_VISITS, "B2": B2_VISITS}
QUERY_MODES = {"C": "fresh", "D": "history", "C18": "fresh"}
QUERY_VISITS = {"C": FULL_VISITS, "D": FULL_VISITS, "C18": C18_VISITS}
CANDIDATES = ("A", "B", "B2", "C", "D", "C18")
ORDERS = (("C",), ("B2", "C18"), ("C18", "B2"))
NO_MATE, MATE, UNRESOLVED, EXCLUDED = "不詰", "詰み", "未解決", "対象外"


@dataclass(frozen=True)
class Measurement:
    conclusion: str
    visits: int
    seconds: float
    max_rss_kib: int
    outcome: str
    detail: str | int | None = None

    def text(self):
        if self.conclusion == MATE:
            return f"{MATE} ({self.detail}手)"
        if self.conclusion == UNRESOLVED:
            return f"{UNRESOLVED} ({self.detail})"
        return self.conclusion


@dataclass(frozen=True)
class Branch:
    ply: int
    move: str
    remaining: int
    reason: str
    results: dict[str, Measurement]
    directory: str | None = None

    def departure(self):
        identity = {"ply": self.ply, "move": self.move}
        if self.directory is not None:
            identity["directory"] = self.directory
        return identity


@dataclass
class Sweep:
    first_verified: int
    retry_verified: int
    branches: list[Branch]
    test_run: bool


def graph_measurement(row):
    if row["result"] == "verified":
        conclusion, detail = NO_MATE, None
    elif row["result"] == "unresolved":
        conclusion, detail = UNRESOLVED, row["reason"]
    else:
        raise ValueError(f"unknown graph result: {row['result']}")
    return Measurement(
        conclusion, row["visits"]["total"],
        row["generation_seconds"] + row["verification_seconds"],
        row["resources"]["vm_hwm_kib"], row["result"], detail,
    )


def query_measurement(row):
    outcome = row["outcome"]
    match outcome:
        case "no_mate" | "ends_without_attacker_win":
            conclusion, detail = NO_MATE, None
        case "mate":
            conclusion, detail = MATE, row["mate_plies"]
        case "attacker_wins_by_departure":
            conclusion, detail = MATE, 0
        case "unknown":
            conclusion, detail = UNRESOLVED, row["reason"]
        case "excluded_exhaustion_grace":
            conclusion, detail = EXCLUDED, None
        case _:
            raise ValueError(f"unknown query outcome: {outcome}")
    return Measurement(conclusion, row["visits"], row["seconds"], row["max_rss_kib"], outcome, detail)


def counted(branches):
    return {"count": len(branches), "branches": branches}


def adoption(eligible, successes, hold):
    decision = hold or ("見送り" if not eligible else "採用" if successes else "不採用")
    return {"decision": decision, "eligible": len(eligible), **counted(successes)}


def order_comparison(branches, applicable, hold):
    eligible = [branch for branch in branches if branch.remaining > WINDOW]
    orders = {}
    for order in ORDERS:
        resolved = visits = 0
        for branch in eligible:
            spent = 0
            for name in order:
                result = branch.results[name]
                if name != "B2" and branch.results["C"].conclusion == EXCLUDED:
                    continue
                spent += result.visits
                confirmed_mate = (
                    result.conclusion == MATE and branch.results["D"].conclusion == MATE
                )
                if result.conclusion == NO_MATE or confirmed_mate:
                    resolved += 1
                    visits += spent
                    break
        orders["+".join(order)] = {"resolved": resolved, "visits": visits}
    scores = {name: (-row["resolved"], row["visits"]) for name, row in orders.items()}
    best = min(scores.values())
    tied = [name for name, score in scores.items() if score == best]
    preferred = tied[0] if len(tied) == 1 else "既定の順序"
    return {
        "eligible": len(eligible), "orders": orders, "preferred": preferred,
        "selected": hold or (preferred if applicable else "見送り"),
    }


def summarize(total, first_verified, retry_verified, branches, *, test_run=False):
    branches = [branch for branch in branches if branch.results]
    after_a = [branch for branch in branches if branch.results["A"].conclusion == UNRESOLVED]
    finite = [branch for branch in after_a if "B" in branch.results]
    fresh = [branch for branch in after_a if branch.results["C"].conclusion != EXCLUDED]
    disagreements, mate_lengths, history_only = [], [], []
    both_mate, departure_mates, anomalies = [], [], []
    for branch in branches:
        c, d = branch.results["C"], branch.results["D"]
        issues = [
            {"reason": "contradiction", "candidate": name}
            for name in query_names(branch)
            if branch.results[name].outcome == "unknown"
            and branch.results[name].detail == "contradiction"
        ]
        if c.outcome == "no_mate" and d.outcome == "mate":
            issues.append({"reason": "fresh_no_mate_history_mate"})
        if issues:
            anomalies.append({**branch.departure(), "issues": issues})

        if c.conclusion != d.conclusion:
            disagreements.append({**branch.departure(), "C": c.conclusion, "D": d.conclusion})
            if d.conclusion == NO_MATE:
                history_only.append(branch.departure())
        elif c.conclusion == MATE:
            entry = {**branch.departure(), "C_plies": c.detail, "D_plies": d.detail}
            if c.detail != d.detail:
                mate_lengths.append(entry)
            if c.outcome == d.outcome == "mate" and branch.results["A"].conclusion == UNRESOLVED:
                both_mate.append(entry)
        if "attacker_wins_by_departure" in (c.outcome, d.outcome):
            departure_mates.append({
                **branch.departure(), "C_outcome": c.outcome, "D_outcome": d.outcome,
                "C_plies": c.detail if c.conclusion == MATE else None,
                "D_plies": d.detail if d.conclusion == MATE else None,
            })

    hold = None
    if anomalies:
        hold = "異常あり（判定保留）"
    elif test_run:
        hold = "試験用の設定（判定なし）"
    finite_adoption = adoption(finite, [
        branch.departure() for branch in finite if branch.results["B"].conclusion == NO_MATE
    ], hold)
    fresh_adoption = adoption(fresh, [
        branch.departure() for branch in fresh if branch.results["C"].outcome == "no_mate"
    ], hold)
    return {
        "branches": total,
        "pass1_verified": first_verified,
        "pass2_verified": retry_verified,
        "test_run": test_run,
        "anomalies": anomalies,
        "unresolved": [branch.departure() for branch in branches],
        "unresolved_after_a": [branch.departure() for branch in after_a],
        "finite_graph": finite_adoption,
        "fresh_dfpn": fresh_adoption,
        "confirmed_early_mates": adoption(fresh, both_mate, hold),
        "departure_mates": counted(departure_mates),
        "conclusion_disagreements": counted(disagreements),
        "mate_length_disagreements": counted(mate_lengths),
        "history_only_no_mate": history_only,
        "order_comparison": order_comparison(
            after_a, finite_adoption["decision"] == fresh_adoption["decision"] == "採用", hold,
        ),
    }


def aggregate(runs):
    branches = (
        replace(branch, directory=directory)
        for directory, sweep in runs.items()
        for branch in sweep.branches
        if branch.results
    )
    return {
        "directories": list(runs),
        **summarize(
            sum(len(sweep.branches) for sweep in runs.values()),
            sum(sweep.first_verified for sweep in runs.values()),
            sum(sweep.retry_verified for sweep in runs.values()), branches,
            test_run=any(sweep.test_run for sweep in runs.values()),
        ),
    }


def read_jsonl(path):
    with path.open(encoding="utf-8") as stream:
        for line in stream:
            yield json.loads(line)


def branch_id(row):
    return row["ply"], row["move"]


def insert_once(table, key, row):
    if key in table:
        raise ValueError(f"duplicate result: {key}")
    table[key] = row


def collect_sweep(rows, departures):
    first, retry, trials = {}, {}, {}
    test_run = False
    for row in rows:
        key = branch_id(row)
        pass_num = row["pass"]
        if pass_num == 1:
            insert_once(first, key, row)
            test_run |= row["visit_limit"] != FIRST_VISITS
        elif pass_num == 2:
            insert_once(retry, key, row)
            test_run |= row["visit_limit"] != FULL_VISITS
        elif pass_num == 3:
            trial = row["trial"], row["trial_visit_limit"]
            insert_once(trials.setdefault(key, {}), trial, row)
        else:
            raise ValueError(f"unknown sweep pass: {pass_num}")

    if not first:
        raise ValueError("sweep has no first-pass rows")
    expected = {}
    for departure in departures:
        insert_once(expected, branch_id(departure), departure["deadline_ply"])
    if first.keys() != expected.keys() or any(
        row["deadline_ply"] != expected[key] for key, row in first.items()
    ):
        raise ValueError("first pass does not match the departure list")
    needs_retry = {key for key, row in first.items() if row["result"] != "verified"}
    if needs_retry != retry.keys():
        raise ValueError("pass 2 does not cover all and only the unresolved branches in pass 1")
    unresolved = {key for key, row in retry.items() if row["result"] != "verified"}
    if unresolved != trials.keys():
        raise ValueError("trials do not cover all and only the unresolved branches in pass 2")

    branches = []
    for (ply, move), initial in first.items():
        key = ply, move
        row = retry.get(key, initial)
        deadline = expected[key]
        if row["deadline_ply"] != deadline:
            raise ValueError(f"retry deadline differs from departure list at {key}")
        remaining = deadline - ply
        results = {}
        if key in unresolved:
            attempts = trials[key]
            graph = [attempt for (kind, _), attempt in attempts.items() if kind == "graph"]
            finite = sorted(
                (limit for kind, limit in attempts if kind == "finite"), reverse=True,
            )
            finite_count = 2 if remaining > WINDOW else 0
            if len(graph) != 1 or len(finite) != finite_count or len(attempts) != 1 + finite_count:
                raise ValueError(f"unexpected trials at {key}: {list(attempts)}")
            candidates = {"A": graph[0]}
            if finite_count:
                full, short = finite
                candidates.update(B=attempts["finite", full], B2=attempts["finite", short])
            for name, attempt in candidates.items():
                if attempt["deadline_ply"] != deadline:
                    raise ValueError(f"trial deadline differs from departure list at {key}")
                test_run |= attempt["trial_visit_limit"] != TRIAL_VISITS[name]
                results[name] = graph_measurement(attempt)
        branches.append(Branch(ply, move, remaining, row["reason"], results))
    return Sweep(len(first) - len(retry), len(retry) - len(unresolved), branches, test_run)


def query_names(branch):
    if not branch.results:
        return ()
    return ("C", "D", "C18") if branch.remaining > WINDOW else ("C", "D")


def collect_queries(sweep, rows):
    queries = {}
    for row in rows:
        insert_once(queries, (*branch_id(row), row["candidate"]), row)
    for branch in sweep.branches:
        for name in query_names(branch):
            row = queries.pop((branch.ply, branch.move, name))
            if row["remaining"] != branch.remaining:
                raise ValueError(f"query and sweep deadlines differ at {(branch.ply, branch.move)}")
            sweep.test_run |= (row["mode"], row["visit_limit"], row["hash_mib"]) != (
                QUERY_MODES[name], QUERY_VISITS[name], HASH_MIB,
            )
            branch.results[name] = query_measurement(row)
    if queries:
        raise ValueError(f"unexpected query results: {list(queries)}")


def read_sweep(out):
    return collect_sweep(read_jsonl(out / "sweep.jsonl"), read_jsonl(out / "departures.jsonl"))


def read_run(out):
    sweep = read_sweep(out)
    collect_queries(sweep, read_jsonl(out / "queries.jsonl"))
    return sweep


def write_json(path, data):
    with path.open("w", encoding="utf-8") as stream:
        json.dump(data, stream, ensure_ascii=False, indent=2)
        stream.write("\n")


def write_reports(out, sweep):
    summary = summarize(
        len(sweep.branches), sweep.first_verified, sweep.retry_verified, sweep.branches,
        test_run=sweep.test_run,
    )
    with (out / "branches.csv").open("w", newline="", encoding="utf-8") as stream:
        writer = csv.writer(stream)
        fields = ("conclusion", "visits", "seconds", "max_rss_kib")
        writer.writerow([
            "ply", "move", "remaining", "sweep_reason",
            *(f"{name}_{field}" for name in CANDIDATES for field in fields),
        ])
        for branch in sweep.branches:
            row = [branch.ply, branch.move, branch.remaining, branch.reason]
            for name in CANDIDATES:
                if name in branch.results:
                    result = branch.results[name]
                    row.extend((result.text(), result.visits, result.seconds, result.max_rss_kib))
                else:
                    row.extend((None,) * len(fields))
            writer.writerow(row)
    write_json(out / "summary.json", summary)


def scope(cpu):
    return [
        "systemd-run", "--user", "--scope", "--slice=compute.slice", "-p", "MemoryMax=16G",
        "-p", "MemorySwapMax=0", "--", "taskset", "-c", str(cpu),
    ]


def max_rss(path):
    label = "Maximum resident set size (kbytes):"
    for line in path.read_text(encoding="utf-8").splitlines():
        line = line.lstrip()
        if line.startswith(label):
            return int(line.removeprefix(label))
    raise ValueError("GNU time did not report maximum resident set size")


def run(args):
    first, full, short, fresh_short = args.visits
    args.out.mkdir()
    launch = scope(args.cpu)
    tool, query = args.tool.resolve(), args.query.resolve()
    with (args.out / "departures.jsonl").open("w", encoding="utf-8") as stream:
        subprocess.run([*launch, tool, "list", "--input", "usi", args.puzzle], stdout=stream, check=True)
    with (args.out / "sweep.jsonl").open("w", encoding="utf-8") as stream:
        subprocess.run([
            *launch, tool, "all", "--strategy", "pn", "--exit", "timed",
            "--frontier", "dfs", "--reply-order", "closing", "--sharing", "exits",
            "--early-arrivals", "expand", "--pn-stall", "sweep", "--reply-hints", "line-and-checked",
            "--finite-window", str(WINDOW), "--retry-visits", str(full), "--input", "usi",
            "--memory-budget-mib", str(MEMORY_BUDGET_MIB),
            "--trials", f"graph:{full},finite:{full},finite:{short}",
            args.puzzle, str(first), str(VERTICES),
        ], stdout=stream, check=True)
    sweep = read_sweep(args.out)
    with (args.out / "queries.jsonl").open("w", encoding="utf-8") as stream, \
         NamedTemporaryFile(dir=args.out) as timing:
        env = {**os.environ, "LC_ALL": "C"}
        for branch in sweep.branches:
            for name in query_names(branch):
                mode = QUERY_MODES[name]
                visits = fresh_short if name == "C18" else full
                if args.query_visit_cap is not None:
                    visits = min(visits, args.query_visit_cap)
                completed = subprocess.run([
                    *launch, "/usr/bin/time", "-v", "-o", timing.name, query,
                    "--puzzle", args.puzzle, "--ply", str(branch.ply), "--move", branch.move,
                    "--mode", mode, "--visits", str(visits), "--hash-mib", str(HASH_MIB),
                ], stdout=subprocess.PIPE, encoding="utf-8", env=env, check=True)
                row = json.loads(completed.stdout)
                if (branch_id(row) != (branch.ply, branch.move) or row["remaining"] != branch.remaining
                        or (row["mode"], row["visit_limit"], row["hash_mib"]) != (mode, visits, HASH_MIB)):
                    raise ValueError(f"query reply does not match {name} at {(branch.ply, branch.move)}")
                row["candidate"] = name
                row["max_rss_kib"] = max_rss(Path(timing.name))
                stream.write(json.dumps(row, ensure_ascii=False) + "\n")
                stream.flush()
    collect_queries(sweep, read_jsonl(args.out / "queries.jsonl"))
    write_reports(args.out, sweep)


def main():
    command = sys.argv[1] if len(sys.argv) > 1 else None
    if command in ("summarize", "aggregate"):
        parser = argparse.ArgumentParser(
            prog=f"{sys.argv[0]} {command}",
            description="Read a departures.jsonl list and the sweep and query results of each experiment.",
        )
        parser.add_argument("--out", type=Path, required=True)
        if command == "aggregate":
            parser.add_argument("directories", nargs="+", type=Path)
        args = parser.parse_args(sys.argv[2:])
        try:
            if command == "summarize":
                write_reports(args.out, read_run(args.out))
            else:
                runs = {}
                for directory in args.directories:
                    path = directory.resolve()
                    if str(path) in runs:
                        raise ValueError(f"duplicate experiment directory: {path}")
                    runs[str(path)] = read_run(path)
                write_json(args.out, aggregate(runs))
        except (ValueError, KeyError, OSError) as error:
            parser.exit(1, f"phase1: {error}\n")
        return

    parser = argparse.ArgumentParser(description="Run the phase 1 branch certificate comparison.")
    parser.add_argument("--tool", type=Path, required=True, help="path to branch-certificates")
    for argument in ("--query", "--puzzle", "--out"):
        parser.add_argument(argument, type=Path, required=True)
    parser.add_argument("--cpu", type=int, required=True)
    parser.add_argument(
        "--visits", type=int, nargs=4, metavar=("FIRST", "FULL", "B2", "C18"),
        default=(FIRST_VISITS, FULL_VISITS, B2_VISITS, C18_VISITS),
        help="override the visit limits for a small test run",
    )
    parser.add_argument(
        "--query-visit-cap", type=int,
        help="cap each bounded query independently for a small test run",
    )
    args = parser.parse_args()
    first, full, short, fresh_short = args.visits
    if not (0 < first < full and short > 0 and fresh_short > 0 and short + fresh_short == full):
        parser.error("visit limits must be positive, with FIRST < FULL and B2 + C18 = FULL")
    if args.query_visit_cap is not None and args.query_visit_cap <= 0:
        parser.error("--query-visit-cap must be positive")
    if args.cpu < 0:
        parser.error("CPU must be a logical CPU number")
    try:
        run(args)
    except (ValueError, KeyError, OSError, subprocess.CalledProcessError) as error:
        parser.exit(1, f"phase1: {error}\n")


if __name__ == "__main__":
    main()
