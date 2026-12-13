"""Trace the clock scaling signal on replays, without using the clock to end normal iterations."""
from collections import Counter, defaultdict
from hashlib import sha256
import json
import os
from pathlib import Path
import re
import subprocess
import sys
from tempfile import TemporaryFile

PAIRS, HANDS = 4, 100
GO = "go depth 14 nodes 120000 btime 3600000 wtime 3600000 binc 100 winc 100 byoyomi 0\n"


def positions(directory, number, game_no):
    pair = json.loads((directory / "pairs" / f"{number:020}.json").read_text())
    game = pair["games"][game_no - 1]
    if pair["pair_number"] != number or game["candidate_color"] != ("black", "white")[game_no - 1]:
        raise ValueError((number, game_no))
    moves, count = pair["opening"]["moves"].copy(), 0
    for turn in game["turns"]:
        if turn["side"] == game["candidate_color"]:
            count += 1
            yield "position startpos moves " + " ".join(moves) + "\n"
            if count == HANDS:
                return
        moves.append(turn["response"]["usi"])
    raise ValueError((directory, number, game_no, count))


def query(p, message, prefix):
    p.stdin.write(message)
    p.stdin.flush()
    lines = []
    for line in p.stdout:
        if "error" in line.lower():
            raise ValueError(line)
        lines.append(line.strip())
        if line.startswith(prefix):
            return lines
    raise ValueError(lines[-5:])


def factors(line):
    tag, d, prev, prior, score, pawn, drop, steady, change, effort, base, scaled, roots, stable = line.split()
    if tag != "factors" or stable not in ("true", "false"):
        raise ValueError(line)
    value, old, unit = map(int, (score, prior, pawn))
    if prev == "None":
        avg, fall = None, 1728
    else:
        avg = int(re.fullmatch(r"Some\((-?\d+)\)", prev)[1])
        delta = 2003 * (avg - value) + 2193 * (old - value)
        term = abs(delta) // unit
        fall = min(1728, max(576, 69 + (-term if delta < 0 else term)))
    total = int(base) * fall * int(steady) * int(change) * int(effort) // 1000**4
    if int(roots) == 1:
        total = min(total, 500)
    if (fall, total) != (int(drop), int(scaled)):
        raise ValueError((line, fall, total))
    return dict(depth=int(d), previous=avg, prior=old, value=value, pawn=unit, fall=fall,
                stability=int(steady), change=int(change), effort=int(effort),
                base=int(base), scaled=total, roots=int(roots), stable=(stable == "true"))


def replay(exe, net, commands, trace):
    setup = ("usi\nsetoption name RuleSet value lishogi\nsetoption name Threads value 1\n"
             "setoption name ResignValue value 99999\nsetoption name USI_Hash value 256\n"
             f"setoption name EvalFile value {net}\nisready\n")
    # The search and protocol threads can write simultaneously. Keep the streams separate.
    offset = 0
    with TemporaryFile() as journal, subprocess.Popen(
            [exe, "--protocol", "usi"], stdin=subprocess.PIPE, stdout=subprocess.PIPE,
            stderr=journal, text=True) as p:
        try:
            if f"info string network_sha256 {net.stem}" not in query(p, setup, "readyok"):
                raise ValueError(net)
            query(p, "usinewgame\nisready\n", "readyok")
            for own, position in enumerate(commands, 1):
                output = query(p, position + GO, "bestmove ")
                end = os.fstat(journal.fileno()).st_size
                data = os.pread(journal.fileno(), end - offset, offset)
                if len(data) != end - offset:
                    raise ValueError("short trace")
                offset = end
                factors_log = [factors(s) for s in data.decode().splitlines()]
                progress = [re.sub(r" nps \d+ time \d+ ", " ", s)
                            for s in output if s.startswith("info depth ") and " nps " in s]
                stop, = [s.split()[3] for s in output if s.startswith("info string stop ")]
                if not progress or (stop not in ("depth", "nodes") and
                                    not (stop == "soft" and " score mate " in progress[-1])):
                    raise ValueError((own, output[-6:]))
                if trace:
                    bests = []
                    for d, (row, info) in enumerate(zip(factors_log, progress, strict=True), 1):
                        bests.append(info.split(" pv ")[1].split()[0])
                        row["best"] = bests[-1]
                        row["nodes"] = int(info.split(" nodes ")[1].split()[0])
                        row["mate"] = " score mate " in info
                        if d != row["depth"] or d != int(info.split()[2]):
                            raise ValueError((info, row))
                        if row["stable"] != (d >= 5 and len(set(bests[-5:])) == 1):
                            raise ValueError((bests, row))
                        if d > 4 and row["prior"] != factors_log[d - 5]["value"]:
                            raise ValueError((d, row))
                        if (row["previous"] is None) != (own == 1):
                            raise ValueError((own, row))
                elif factors_log:
                    raise ValueError("instrumented reference")
                digest = sha256("\n".join([*progress, stop, output[-1]]).encode()).hexdigest()
                yield digest, stop, factors_log
            p.stdin.write("quit\n")
            p.stdin.close()
            if p.wait(timeout=15) or p.stdout.read() or os.fstat(journal.fileno()).st_size != offset:
                raise ValueError("unclean exit")
        finally:
            if p.poll() is None:
                p.stdin.close()


def measure(reference, instrumented, *names):
    for name in names:
        directory = Path("data/matches", name)
        m = json.loads((directory / "manifest.json").read_text())
        if m["rules_source"] != "lishogi" or m["ponder"]:
            raise ValueError(name)
        for role in ("candidate", "baseline"):
            net = Path(dict(m[role]["options"])["EvalFile"])
            if net.stem != m[role]["network_sha256"]:
                raise ValueError(net)
            for i in range(1, PAIRS + 1):
                for j in (1, 2):
                    commands = list(positions(directory, i, j))
                    actual = list(replay(instrumented, net, commands, True))
                    check = list(replay(reference, net, commands, False))
                    for own, (row, expected) in enumerate(zip(actual, check, strict=True), 1):
                        if row[:2] != expected[:2]:
                            raise ValueError((name, role, i, j, own, row[:2], expected[:2]))
                        print(json.dumps(dict(run=name, role=role, network=net.stem,
                                              pair=i, game=j, own=own, digest=row[0],
                                              stop=row[1], iterations=row[2])))
                    sys.stdout.flush()
                    print(name, role, i, j, len(actual), file=sys.stderr, flush=True)


def summarize(path):
    rows = [json.loads(s) for s in Path(path).read_text().splitlines()]
    runs = sorted({r["run"] for r in rows})
    if len(runs) != 2 or len(rows) != 8 * PAIRS * HANDS:
        raise ValueError((runs, len(rows)))
    by = defaultdict(dict)
    for row in rows:
        key = row["run"], row["pair"], row["game"], row["own"]
        by[key][row["role"]] = row["iterations"]
    if len(by) * 2 != len(rows) or any(len(cases) != 2 for cases in by.values()):
        raise ValueError("missing sides")
    print("positions", len(by), "stops", Counter(row["stop"] for row in rows))
    print("iterations", sum(len(row["iterations"]) for row in rows),
          "pawn", Counter(r["pawn"] for row in rows for r in row["iterations"]))
    for d in (8, 10, 12):
        values = defaultdict(list)
        excluded = Counter()
        for (name, pair, game, own), cases in by.items():
            if own == 1:
                excluded["first"] += 1
                continue
            if any(len(seq) < d + 2 for seq in cases.values()):
                excluded["depth"] += 1
                continue
            if any(seq[d - 1]["roots"] < 2 for seq in cases.values()):
                excluded["roots"] += 1
                continue
            if any(r["mate"] for seq in cases.values() for r in seq[:d + 2]):
                excluded["mate"] += 1
                continue
            for role, seq in cases.items():
                item = seq[d - 1]
                group = {576: "min", 1728: "max"}.get(item["fall"], "between")
                changed = int(item["best"] != seq[d + 1]["best"])
                values[role].append((name, group, item["stable"], changed))
        print("excluded", d, excluded)
        for role, items in sorted(values.items()):
            print("depth", d, role, len(items))
            for subset in ("all", "unstable", "stable", *runs):
                rates = []
                for group in ("min", "between", "max"):
                    selected = [diff for run, k, stable, diff in items if k == group and
                                subset in {"all", run, "stable" if stable else "unstable"}]
                    rates.append((group, sum(selected), len(selected)))
                print(subset, rates)


if __name__ == "__main__":
    if sys.argv[1] == "measure":
        measure(*sys.argv[2:])
    elif sys.argv[1] == "summarize":
        summarize(sys.argv[2])
    else:
        raise ValueError(sys.argv[1])