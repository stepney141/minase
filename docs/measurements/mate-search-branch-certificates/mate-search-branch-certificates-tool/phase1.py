#!/usr/bin/env python3
import argparse
import csv
from dataclasses import dataclass
import json
import os
from pathlib import Path
import subprocess
import sys
from tempfile import NamedTemporaryFile


WINDOW = 12
VERTICES = 6_000_000
HASH_MIB = 1024
CANDIDATES = ("A", "B", "B2", "C", "D", "C18")
ORDERS = (("C",), ("B2", "C18"), ("C18", "B2"))
NO_MATE, MATE, UNRESOLVED, EXCLUDED = "不詰", "詰み", "未解決", "対象外"


@dataclass(frozen=True)
class Measurement:
    conclusion: str
    visits: int
    seconds: float
    max_rss_kib: int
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

    def departure(self):
        return {"ply": self.ply, "move": self.move}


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
        row["resources"]["vm_hwm_kib"], detail,
    )


def query_measurement(row):
    match row["outcome"]:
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
        case outcome:
            raise ValueError(f"unknown query outcome: {outcome}")
    return Measurement(conclusion, row["visits"], row["seconds"], row["max_rss_kib"], detail)


def counted(branches):
    return {"count": len(branches), "branches": branches}


def adoption(eligible, successes):
    decision = "見送り" if not eligible else "採用" if successes else "不採用"
    return {"decision": decision, "eligible": len(eligible), **counted(successes)}


def order_comparison(branches, applicable):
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
                if result.conclusion == NO_MATE or (name != "B2" and result.conclusion == MATE):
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
        "selected": preferred if applicable else "見送り",
    }


def summarize(total, first_verified, retry_verified, branches):
    branches = [branch for branch in branches if branch.results]
    after_a = [branch for branch in branches if branch.results["A"].conclusion == UNRESOLVED]
    finite = [branch for branch in after_a if "B" in branch.results]
    fresh = [branch for branch in after_a if branch.results["C"].conclusion != EXCLUDED]
    finite_adoption = adoption(finite, [
        branch.departure() for branch in finite if branch.results["B"].conclusion == NO_MATE
    ])
    fresh_adoption = adoption(fresh, [
        branch.departure() for branch in fresh if branch.results["C"].conclusion == NO_MATE
    ])
    disagreements, mate_lengths, history_only, both_mate = [], [], [], []
    for branch in branches:
        c, d = branch.results["C"], branch.results["D"]
        if c.conclusion != d.conclusion:
            disagreements.append({**branch.departure(), "C": c.conclusion, "D": d.conclusion})
            if d.conclusion == NO_MATE:
                history_only.append(branch.departure())
        elif c.conclusion == MATE:
            entry = {**branch.departure(), "C_plies": c.detail, "D_plies": d.detail}
            if c.detail != d.detail:
                mate_lengths.append(entry)
            if branch.results["A"].conclusion == UNRESOLVED:
                both_mate.append(entry)
    return {
        "branches": total,
        "pass1_verified": first_verified,
        "pass2_verified": retry_verified,
        "unresolved": [branch.departure() for branch in branches],
        "unresolved_after_a": [branch.departure() for branch in after_a],
        "finite_graph": finite_adoption,
        "fresh_dfpn": fresh_adoption,
        "confirmed_early_mates": adoption(fresh, both_mate),
        "conclusion_disagreements": counted(disagreements),
        "mate_length_disagreements": counted(mate_lengths),
        "history_only_no_mate": history_only,
        "order_comparison": order_comparison(
            branches, finite_adoption["decision"] == fresh_adoption["decision"] == "採用",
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


def collect_sweep(rows):
    first, retry, trials = {}, {}, {}
    for row in rows:
        key = branch_id(row)
        pass_num = row["pass"]
        if pass_num == 1:
            insert_once(first, key, row)
        elif pass_num == 2:
            insert_once(retry, key, row)
        elif pass_num == 3:
            trial = row["trial"], row["trial_visit_limit"]
            insert_once(trials.setdefault(key, {}), trial, row)
        else:
            raise ValueError(f"unknown sweep pass: {pass_num}")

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
        remaining = row["deadline_ply"] - ply
        results = {}
        if key in unresolved:
            full = row["visit_limit"]
            attempts = trials[key]
            results["A"] = graph_measurement(attempts.pop(("graph", full)))
            if remaining > WINDOW:
                results["B"] = graph_measurement(attempts.pop(("finite", full)))
                [(kind, short)] = attempts
                if kind != "finite" or not 0 < short < full:
                    raise ValueError(f"expected a smaller finite trial at {key}")
                results["B2"] = graph_measurement(attempts.pop((kind, short)))
            if attempts:
                raise ValueError(f"unexpected trials at {key}: {list(attempts)}")
        branches.append(Branch(ply, move, remaining, row["reason"], results))
    return len(first), len(first) - len(retry), len(retry) - len(unresolved), branches


def query_names(branch):
    if not branch.results:
        return ()
    return ("C", "D", "C18") if branch.remaining > WINDOW else ("C", "D")


def write_reports(out, sweep):
    total, first_verified, retry_verified, branches = sweep
    queries = {}
    for row in read_jsonl(out / "queries.jsonl"):
        insert_once(queries, (*branch_id(row), row["candidate"]), row)
    for branch in branches:
        for name in query_names(branch):
            row = queries.pop((branch.ply, branch.move, name))
            if row["remaining"] != branch.remaining:
                raise ValueError(f"query and sweep deadlines differ at {(branch.ply, branch.move)}")
            branch.results[name] = query_measurement(row)
    if queries:
        raise ValueError(f"unexpected query results: {list(queries)}")

    summary = summarize(total, first_verified, retry_verified, branches)
    with (out / "branches.csv").open("w", newline="", encoding="utf-8") as stream:
        writer = csv.writer(stream)
        fields = ("conclusion", "visits", "seconds", "max_rss_kib")
        writer.writerow([
            "ply", "move", "remaining", "sweep_reason",
            *(f"{name}_{field}" for name in CANDIDATES for field in fields),
        ])
        for branch in branches:
            row = [branch.ply, branch.move, branch.remaining, branch.reason]
            for name in CANDIDATES:
                if name in branch.results:
                    result = branch.results[name]
                    row.extend((result.text(), result.visits, result.seconds, result.max_rss_kib))
                else:
                    row.extend((None,) * len(fields))
            writer.writerow(row)
    with (out / "summary.json").open("w", encoding="utf-8") as stream:
        json.dump(summary, stream, ensure_ascii=False, indent=2)
        stream.write("\n")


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
    query = args.query.resolve()
    with (args.out / "sweep.jsonl").open("w", encoding="utf-8") as stream:
        subprocess.run([
            *launch, args.tool.resolve(), "all", "--strategy", "pn", "--exit", "timed",
            "--frontier", "dfs", "--reply-order", "closing", "--sharing", "exits",
            "--early-arrivals", "expand", "--pn-stall", "sweep", "--reply-hints", "line-and-checked",
            "--finite-window", str(WINDOW), "--retry-visits", str(full), "--input", "usi",
            "--trials", f"graph:{full},finite:{full},finite:{short}",
            args.puzzle, str(first), str(VERTICES),
        ], stdout=stream, check=True)
    sweep = collect_sweep(read_jsonl(args.out / "sweep.jsonl"))
    with (args.out / "queries.jsonl").open("w", encoding="utf-8") as stream, \
         NamedTemporaryFile(dir=args.out) as timing:
        env = {**os.environ, "LC_ALL": "C"}
        for branch in sweep[-1]:
            for name in query_names(branch):
                mode = "history" if name == "D" else "fresh"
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
    write_reports(args.out, sweep)


def main():
    if sys.argv[1:2] == ["summarize"]:
        parser = argparse.ArgumentParser(prog=f"{sys.argv[0]} summarize")
        parser.add_argument("--out", type=Path, required=True)
        args = parser.parse_args(sys.argv[2:])
        try:
            write_reports(args.out, collect_sweep(read_jsonl(args.out / "sweep.jsonl")))
        except (ValueError, KeyError, OSError) as error:
            parser.exit(1, f"phase1: {error}\n")
        return

    parser = argparse.ArgumentParser(description="Run the phase 1 branch certificate comparison.")
    for argument in ("--tool", "--query", "--puzzle", "--out"):
        parser.add_argument(argument, type=Path, required=True)
    parser.add_argument("--cpu", type=int, required=True)
    parser.add_argument(
        "--visits", type=int, nargs=4, metavar=("FIRST", "FULL", "B2", "C18"),
        default=(2_000_000, 20_000_000, 2_000_000, 18_000_000),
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
