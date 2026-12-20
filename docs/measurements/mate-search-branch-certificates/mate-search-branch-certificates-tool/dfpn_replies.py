#!/usr/bin/env python3
"""Compare df-pn reply dumps and the independent verifier on Matenro departures."""

import argparse
from collections import Counter
from concurrent.futures import ThreadPoolExecutor, as_completed
from contextlib import contextmanager
import csv
import json
import os
from pathlib import Path
import subprocess
import time

VISITS = 20_000_000
SCREEN = 2_000
HASH_MIB = 1_024
VERTICES = 6_000_000
CHILD_BUDGET_MIB = 5_632
HARD = (
    (551, "75,74,144,0"),
    (753, "14,15,144,0"),
    (753, "80,68,144,0"),
    (901, "60,86,144,0"),
    (901, "84,97,144,0"),
    (1079, "84,97,144,0"),
)
EASY = ((3, "25,12,144,0"), (15, "20,19,144,0"), (1, "13,12,144,0"))
CORPUS = (
    "reg_01_unanswered_check_capture_e1",
    "reg_02_defender_captures_attacker_royal",
    "reg_04_lion_two_stage_capture",
    "reg_05_l0_unsupported_lion_bare_king_reject",
    "reg_09_no_checking_moves_nomate",
)


def square(file, rank):
    if not (1 <= file <= 12 and 1 <= rank <= 12):
        raise ValueError(f"square outside the board: {file}, {rank}")
    return f"{file}{'abcdefghijkl'[rank - 1]}"


def audit_line(text):
    tokens = text.split()
    count = int(tokens[144])
    if count != 3257 or len(tokens[145:]) != count:
        raise ValueError("unexpected Matenro line length")
    moves = []
    for token in tokens[145:]:
        digits = token.removesuffix("+")
        if len(digits) != 8 or not digits.isdigit():
            raise ValueError(f"invalid audit line move {token}")
        fields = [int(digits[i:i + 2]) for i in range(0, 8, 2)]
        move = square(*fields[:2]) + square(*fields[2:])
        moves.append(move + "+" if token.endswith("+") else move)
    return moves


def audit_move(encoded):
    start, end, mid, promote = map(int, encoded.split(","))
    if promote not in (0, 1):
        raise ValueError(f"invalid promotion flag in {encoded}")
    indices = [start, end] if mid == 144 else [start, mid, end]
    return "".join(square(n // 12 + 1, n % 12 + 1) for n in indices) + ("+" if promote else "")


def limits(core, mib):
    return ["taskset", "-c", str(core), "prlimit", f"--as={mib << 20}", "--"]


class Engine:
    def __init__(self, proc):
        self.proc = proc

    def send(self, command):
        self.proc.stdin.write(command + "\n")
        self.proc.stdin.flush()

    def until(self, expected):
        lines = []
        for line in self.proc.stdout:
            line = line.rstrip("\n")
            if line.startswith("info string error"):
                raise RuntimeError(line)
            lines.append(line)
            if line == expected or line.startswith(expected + " "):
                return lines
        raise RuntimeError(f"USI ended before {expected}: {lines[-4:]}")

    def position(self, sfen, moves):
        command = f"position sfen {sfen}"
        self.send(command + " moves " + " ".join(moves) if moves else command)

    def replies(self, sfen, moves):
        self.position(sfen, moves)
        self.send("moves")
        return self.until("moves")[-1].split()[1:]

    def go(self, sfen, moves, limit):
        start = time.monotonic()
        self.position(sfen, moves)
        self.send(f"go mate infinite nodes {limit}")
        lines = self.until("checkmate")
        (stats,) = (line for line in lines if line.startswith("info string mate-stats "))
        row = dict(token.split("=", 1) for token in stats.split()[3:])
        if "error" in row:
            raise RuntimeError(f"mate solver error after {moves[-3:]}: {row['error']}")
        for key in ("visits", "nodes", "research_nodes", "verifier_positions", "core_us", "verify_us", "total_us"):
            row[key] = int(row[key])
        if not 0 < row["visits"] <= limit:
            raise RuntimeError(f"out-of-budget visits: {row['visits']} for a limit of {limit}")
        return {**row, "checkmate": lines[-1], "wall_seconds": time.monotonic() - start}


@contextmanager
def engine(path, core, mib, rules, eval_file, stderr_path, *, hash_mib=HASH_MIB, force=False, dump=None):
    env = os.environ.copy()
    env.pop("MSS_FORCE_RESOLVE", None)
    env.pop("MSS_REPLY_DUMP", None)
    if force:
        env["MSS_FORCE_RESOLVE"] = "1"
    if dump is not None:
        env["MSS_REPLY_DUMP"] = str(dump)
    with stderr_path.open("w") as stderr, subprocess.Popen(
        [*limits(core, mib), str(path), "--protocol", "usi"],
        stdin=subprocess.PIPE,
        stdout=subprocess.PIPE,
        stderr=stderr,
        text=True,
        env=env,
        bufsize=1,
    ) as proc:
        usi = Engine(proc)
        try:
            usi.send("usi")
            usi.until("usiok")
            for name, value in (("RuleSet", rules), ("USI_Hash", 1), ("EvalFile", eval_file), ("MateGoal", "any")):
                usi.send(f"setoption name {name} value {value}")
            usi.send("isready")
            usi.until("readyok")
            usi.send(f"setoption name USI_Hash value {hash_mib}")
            usi.send("usinewgame")
            yield usi
            usi.send("quit")
            if proc.wait(timeout=10) != 0:
                raise RuntimeError(f"USI exited unsuccessfully; see {stderr_path}")
        finally:
            if proc.poll() is None:
                proc.kill()
                proc.wait()


def generator_rows(path):
    final = {}
    with path.open() as source:
        for line in source:
            row = json.loads(line)
            branch = row["ply"], row["move"]
            if branch in final and row["pass"] <= final[branch]["pass"]:
                raise ValueError(f"out-of-order generator passes for {branch}")
            final[branch] = {
                "pass": row["pass"],
                "verified": row["result"] == "verified",
                "reason": row["reason"],
                "visits": row["visits"]["total"],
                "visit_limit": row["visit_limit"],
                "seconds": row["generation_seconds"] + row["verification_seconds"],
            }
    return final


def sample(args, generator):
    unresolved = {branch for branch, row in generator.items() if not row["verified"]}
    with args.unresolved_tsv.open() as source:
        counts = {int(row["ply"]): int(row["departures"]) for row in csv.DictReader(source, delimiter="\t")}
    if len(generator) != 4678 or len(unresolved) != 155 or Counter(ply for ply, _ in unresolved) != counts:
        raise ValueError("the generator JSONL and unresolved-by-ply TSV do not match the fixed population")
    if not set(HARD) <= unresolved:
        raise ValueError("hard departures must appear in the unresolved population")
    ordered = sorted(unresolved.difference(HARD), key=lambda branch: (branch[0], tuple(map(int, branch[1].split(",")))))
    # Include both ends of the population after removing the six named departures.
    ranks = [i * (len(ordered) - 1) // 29 for i in range(30)]
    targets = [("hard", *branch) for branch in HARD] + [("sample", *ordered[i]) for i in ranks]
    with (args.audit_dir / "lower.csv").open() as source:
        audit = {(int(row["ply"]), row["move"]) for row in csv.DictReader(source)}
    for _, ply, move in targets:
        branch = ply, move
        if branch not in audit:
            raise ValueError(f"a selected departure is absent from lower.csv: {branch}")
        if generator[branch]["visit_limit"] != VISITS:
            raise ValueError(f"missing matched generator budget for {branch}")
    return targets


def branch_row(args, inputs, core, mib, target):
    group, ply, encoded = target
    start = time.monotonic()
    directory = args.out / f"{ply}-{encoded.replace(',', '_')}"
    directory.mkdir(exist_ok=False)
    prefix = [*inputs["line"][:ply - 1], audit_move(encoded)]
    budget = VISITS
    screen = []
    survivors = []
    screen_disproof = None
    with engine(inputs["diagnostic"], core, mib, "JCSA", args.eval_file, directory / "screen.stderr", force=True) as usi:
        replies = usi.replies(inputs["sfen"], prefix)
        for reply in replies:
            if budget == 0:
                break
            stats = usi.go(inputs["sfen"], [*prefix, reply], min(SCREEN, budget))
            screen.append({"reply": reply, **stats})
            budget -= stats["visits"]
            if stats["core"] == "nomate":
                screen_disproof = reply
                break
            if stats["verified"] != "mate":
                survivors.append(reply)
    if screen_disproof is not None:
        # Give the candidate room to extract its replies beyond the 2,000-visit screen.
        # This fresh repeat is charged in addition to the screen, like every other query.
        survivors = [screen_disproof]
    detailed = []
    chosen = None
    check = None
    dump = directory / "replies.tsv"
    if survivors and budget:
        with engine(inputs["diagnostic"], core, mib, "JCSA", args.eval_file, directory / "search.stderr", force=True, dump=dump) as usi:
            for i, reply in enumerate(survivors):
                limit = budget // (len(survivors) - i)
                if limit == 0:
                    break
                stats = usi.go(inputs["sfen"], [*prefix, reply], limit)
                detailed.append({"reply": reply, "limit": limit, **stats})
                budget -= stats["visits"]
                if stats["core"] == "nomate":
                    chosen = detailed[-1]
                    break
    if screen_disproof is not None and chosen is None:
        raise RuntimeError(f"screen disproof did not recur at ply {ply}, move {encoded}")
    if chosen is not None:
        command = [
            *limits(core, mib), str(inputs["prototype"]), "dfpn-check", "--complete", str(inputs["puzzle"]),
            str(budget), str(VERTICES), str(ply), encoded, chosen["reply"], str(dump),
        ]
        check = json.loads(subprocess.run(command, text=True, stdout=subprocess.PIPE, check=True).stdout)
        if check["extraction_visits"] > chosen["visits"] or check["prototype_visits"] > budget:
            raise RuntimeError(f"visit accounting failed at ply {ply}, move {encoded}")
    elif dump.exists():
        raise RuntimeError(f"unexpected dump without a core disproof at ply {ply}, move {encoded}")
    return {
        "group": group,
        "ply": ply,
        "move": encoded,
        "cpu": core,
        "legal_replies": len(replies),
        "screen": screen,
        "search": detailed,
        "core_disproof": chosen is not None,
        "chosen": chosen,
        "check": check,
        "engine_visits": VISITS - budget,
        "visits": VISITS - budget + (check["prototype_visits"] if check is not None else 0),
        "engine_solving_seconds": sum(item["total_us"] for item in [*screen, *detailed]) / 1_000_000,
        "seconds": time.monotonic() - start,
        "generator_only": inputs["generator"][ply, encoded],
    }


def branch_table(path, rows):
    with path.open("w") as table:
        writer = csv.writer(table, delimiter="\t", lineterminator="\n")
        writer.writerow((
            "group", "ply", "move", "core_disproof", "entry_reply", "product_check", "product_reason",
            "extracted_replies", "map_size", "missing", "extraction_end", "independent", "independent_reason",
            "completion", "completion_reason", "visits", "seconds", "engine_solving_seconds",
            "generator_only", "generator_reason",
            "generator_visits", "generator_seconds",
        ))
        for row in sorted(rows, key=lambda r: (r["ply"], r["move"])):
            candidate = row["chosen"] or {}
            check = row["check"] or {}
            independent = check.get("independent", {})
            completion = check.get("completion") or {}
            base = row["generator_only"]
            writer.writerow((
                row["group"], row["ply"], row["move"], row["core_disproof"], candidate.get("reply"),
                candidate.get("verification"), candidate.get("reason"), check.get("extracted_replies"),
                check.get("map_size"), check.get("missing"), check.get("extraction_end"), independent.get("verified"),
                independent.get("reason"), completion.get("verified"),
                (completion.get("check") or {}).get("reason", completion.get("generation_end")),
                row["visits"], f"{row['seconds']:.6f}", f"{row['engine_solving_seconds']:.6f}",
                base["verified"], base["reason"], base["visits"], f"{base['seconds']:.6f}",
            ))


def campaign(args, targets, inputs):
    if len(set(targets)) != len(targets):
        raise ValueError("duplicate comparison target")
    with (args.out / "targets.tsv").open("x") as target_file:
        csv.writer(target_file, delimiter="\t", lineterminator="\n").writerows([("group", "ply", "move"), *targets])
    rows = []
    mib = CHILD_BUDGET_MIB // len(args.cores)
    # Run one sequential stream on each permitted core; never retain a solver while checking its dump.
    def stream(core, tasks):
        for target in tasks:
            row = branch_row(args, inputs, core, mib, target)
            with (args.out / f"core-{core}.jsonl").open("a") as output:
                print(json.dumps(row), file=output)
            print(f"{row['group']} {row['ply']} {row['move']} core={row['core_disproof']} visits={row['visits']} seconds={row['seconds']:.3f}", flush=True)

    with ThreadPoolExecutor(max_workers=len(args.cores)) as pool:
        futures = [pool.submit(stream, core, targets[i::len(args.cores)]) for i, core in enumerate(args.cores) if i < len(targets)]
        for future in as_completed(futures):
            future.result()
    for core in args.cores[:len(targets)]:
        with (args.out / f"core-{core}.jsonl").open() as source:
            rows.extend(map(json.loads, source))
    rows.sort(key=lambda row: (row["ply"], row["move"]))
    with (args.out / "results.jsonl").open("x") as output:
        for row in rows:
            print(json.dumps(row), file=output)
    branch_table(args.out / "comparison.tsv", rows)
    summary = {}
    for group in ["all", *dict.fromkeys(row["group"] for row in rows)]:
        selected = rows if group == "all" else [row for row in rows if row["group"] == group]
        raw = completed = 0
        for row in selected:
            checks = row["check"] or {}
            raw += checks.get("independent", {}).get("verified", False)
            completed += (checks.get("completion") or {}).get("verified", False)
        summary[group] = {
            "branches": len(selected),
            "core_disproof": sum(row["core_disproof"] for row in selected),
            "independent": raw,
            "completed": completed,
            "generator_only": sum(row["generator_only"]["verified"] for row in selected),
        }
    summary_text = json.dumps(summary)
    (args.out / "summary.json").write_text(summary_text + "\n")
    print(summary_text, flush=True)
    if args.suite == "easy" and any(not (row["check"] or {}).get("independent", {}).get("verified", False) for row in rows):
        raise RuntimeError("an easy branch failed independent checking without completion")


def baseline(args):
    corpus = {row["id"]: row for row in json.loads(args.corpus.read_text())["positions"]}
    checks = ("visits", "core", "verified", "verification", "reason", "checkmate")
    with (args.out / "results.jsonl").open("x") as output:
        for name in CORPUS:
            row = corpus[name]
            observed = {}
            for version, binary in (("base", "minase-base"), ("diagnostic", "minase-phase1-dfpn")):
                with engine(args.data / "bin" / binary, args.cores[0], CHILD_BUDGET_MIB, row["rules"], args.eval_file, args.out / f"{name}.{version}.stderr", hash_mib=16) as usi:
                    observed[version] = usi.go(row["sfen"], row["moves"], 20_000)
            mismatches = [key for key in checks if observed["base"][key] != observed["diagnostic"][key]]
            print(json.dumps({"id": name, "mismatches": mismatches, **observed}), file=output, flush=True)
            if mismatches:
                raise RuntimeError(f"disabled diagnostic differs from base for {name}: {mismatches}")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("suite", choices=("baseline", "easy", "measure", "trial"))
    parser.add_argument("--audit-dir", type=Path, required=True)
    parser.add_argument("--data", type=Path, required=True)
    parser.add_argument("--eval-file", type=Path, required=True)
    parser.add_argument("--out", type=Path, required=True)
    parser.add_argument("--cores", type=lambda text: tuple(map(int, text.split(","))), required=True)
    parser.add_argument("--branch", metavar=("PLY", "MOVE"), nargs=2, action="append")
    args = parser.parse_args()
    if not 1 <= len(args.cores) <= 2 or len(set(args.cores)) != len(args.cores) or not set(args.cores) <= {16, 17, 18, 19}:
        parser.error("use one or two distinct logical CPUs from 16..19")
    if (args.suite == "trial") != bool(args.branch):
        parser.error("--branch is required for trial and not allowed in the fixed suites")
    args.out.mkdir(parents=True, exist_ok=False)
    worktree = Path(__file__).resolve().parents[4]
    args.corpus = worktree / "docs/measurements/mate-search/mate-search-corpus-v1/corpus.json"
    if args.suite == "baseline":
        baseline(args)
        return
    source = args.data / "out/phase1-reply-sweep-hints-all"
    args.unresolved_tsv = source / "all-pn-sweep-hints-exits.unresolved-by-ply.tsv"
    generator = generator_rows(source / "all-pn-sweep-hints-exits.jsonl")
    if args.suite == "measure":
        targets = sample(args, generator)
    elif args.suite == "easy":
        if any(not generator[branch]["verified"] for branch in EASY):
            raise ValueError("easy departures must have passed the generator by itself")
        targets = [("easy", *branch) for branch in EASY]
    else:
        targets = [("trial", int(ply), move) for ply, move in args.branch]
    puzzle = args.audit_dir / "puzzle.txt"
    inputs = {
        "generator": generator,
        "puzzle": puzzle,
        "sfen": json.loads((args.data / "inputs/matenro.json").read_text())["sfen"],
        "line": audit_line(puzzle.read_text()),
        "diagnostic": args.data / "bin/minase-phase1-dfpn",
        "prototype": args.data / "bin/phase1-dfpn-check",
    }
    campaign(args, targets, inputs)


if __name__ == "__main__":
    main()
