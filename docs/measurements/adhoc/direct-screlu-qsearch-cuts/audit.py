"""Replay a single omitted capture, preserving the search up to that decision."""
from collections import Counter
import csv
import json
import os
from pathlib import Path
import random
import re
import runpy
import subprocess
import sys


ROOT = Path(__file__).resolve().parent.parent
PAIR_DIR = Path("data/matches/direct-screlu-evaluation-placement-corrected/pairs")
NO_OVERRIDE = 2**64 - 1
REASONS = ("delta", "threshold", "floor", "count", "exposed", "close")


def cases():
    for i in range(1, 17):
        pair = json.loads((PAIR_DIR / f"{i:020}.json").read_text())
        if pair["pair_number"] != i or len(pair["games"]) != 2:
            raise ValueError(i)
        for j, game in enumerate(pair["games"]):
            k = (64, 145)[(i + j) % 2]
            moves = pair["opening"]["moves"] + [
                t["response"]["usi"] for t in game["turns"] if t["response"]["kind"] == "move"
            ]
            if len(moves) <= k:
                raise ValueError((i, j, k))
            yield [i, j + 1, k], moves[:k]


def removal():
    tables = [{}, {}, {}]
    data = ROOT / "direct-screlu-correction-and-piece-removal/removal-final.csv"
    with data.open() as file:
        for row in csv.reader(file):
            if row[0] == "sample":
                state, network, count, total, *_ = map(int, row[1:])
                tables[network][state] = -total / count
    return tables


def search(exe, net, params, moves, target, limit="nodes 20000"):
    commands = ["usi", "setoption name RuleSet value lishogi",
                f"setoption name EvalFile value {net}", "setoption name USI_Hash value 256"]
    commands.extend(f"setoption name Tune_{k} value {v}" for k, v in params.items())
    commands.extend(["isready", "position startpos moves " + " ".join(moves), "go " + limit, ""])
    result = subprocess.run(
        [exe, "--protocol", "usi"], input="\n".join(commands), capture_output=True, check=True,
        text=True, env=dict(os.environ, MINASE_AUDIT_TARGET=str(target)), timeout=90,
    )
    lines = result.stdout.splitlines()
    if ("readyok" not in lines or "error" in result.stdout.lower()
            or f"info string network_sha256 {net.stem}" not in lines
            or "info string stop " + limit.split()[0] not in lines):
        raise ValueError((net, limit, lines[-3:]))
    reports = [re.sub(r" nps \d+ time \d+ ", " ", line)
               for line in lines if line.startswith("info depth ") and " nps " in line]
    if not reports or [int(s.split()[2]) for s in reports] != list(range(1, len(reports) + 1)):
        raise ValueError(lines[-3:])
    best, = (s for s in lines if s.startswith("bestmove "))
    return result.stderr.splitlines(), reports + [best]


def parse(line):
    w = line.split(" ", 15)
    if w[0] != "audit" or len(w) != 16:
        raise ValueError(line)
    names = "nodes key ply alpha beta static best limit value first second index".split()
    return dict(id=int(w[1]), reason=w[2], mv=w[15],
                **dict(zip(names, map(int, w[3:15]), strict=True)))


def populations(lines, table):
    bins = {label: [] for label in REASONS}
    for i, line in enumerate(lines, 1):
        row = parse(line)
        if row["id"] != i:
            raise ValueError(line)
        if row["nodes"] >= 16_000:
            break
        bins[row["reason"]].append(row)
        if row["reason"] != "delta":
            continue
        states = [s for s in (row["first"], row["second"]) if s != 47]
        if any(s not in table for s in states):
            continue
        gap = row["alpha"] - row["limit"]
        if gap < 0:
            raise ValueError(row)
        if gap + row["value"] < sum(table[s] for s in states):
            bins["exposed"].append(row)
        elif gap <= 500:
            bins["close"].append(row)
    return bins


def replay(call, ref, audit, bins, seed):
    rows = {}
    for i, key in enumerate(REASONS):
        selected = random.Random(seed + i).sample(bins[key], min(3, len(bins[key])))
        for row in selected:
            target = row["id"]
            if target in rows:
                rows[target]["groups"].append(key)
                continue
            (record, result), pv = call(target)
            tag, value, extra = result.split()
            if record != audit[target - 1] or tag != "diagnostic":
                raise ValueError((target, record))
            rows[target] = dict(row, groups=[key], child_score=int(value), extra=int(extra),
                                changed=pv[-1].split()[1] != ref[-1].split()[1], response=pv[-1])
    return list(rows.values())


def deeper(call, ref, rows):
    depth = len(ref) - 1
    candidates = [r for r in rows if r["child_score"] > r["alpha"] or r["changed"]]
    if not candidates:
        return
    limit = f"depth {depth + 2}"
    errors, base = call(NO_OVERRIDE, limit)
    if errors or base[:depth] != ref[:-1] or len(base) != depth + 3:
        raise ValueError(base)
    for r in candidates:
        (line, result), pv = call(r["id"], limit)
        if (any(r[k] != v for k, v in parse(line).items()) or len(pv) != len(base)
                or result != f"diagnostic {r['child_score']} {r['extra']}"):
            raise ValueError((line, result))
        r["deeper"] = [base[-1].split()[1], pv[-1].split()[1]]


def report(mode, inputs):
    counts = Counter()
    all_rows = []
    for case in inputs:
        counts.update(case["counts"])
        all_rows += case["checks"]
    print(mode, "trials", len(all_rows), "bestmove changes", sum(r["changed"] for r in all_rows))
    for k in REASONS:
        s = [r for r in all_rows if k in r["groups"]]
        print(k, counts[k], len(s), sum(r["child_score"] > r["alpha"] for r in s),
              sum(r["changed"] for r in s), sum(r["extra"] for r in s))
    for promoted in (True, False):
        floor = [r for r in all_rows if r["reason"] == "floor"
                 and r["mv"].endswith("true }") == promoted]
        print("floor", promoted, len(floor), sum(r["child_score"] > r["alpha"] for r in floor))


def compare_children(exe, modes, inputs):
    for entry in inputs:
        mode, index = entry["mode"], entry["index"]
        for row in entry["checks"]:
            if row["child_score"] <= row["alpha"]:
                continue
            a, b = row["deeper"]
            if a == b:
                continue
            for name, net, params in modes:
                for nodes in (400_000, 1_600_000):
                    for mv in (a, b):
                        errors, reports = search(exe, net, params, entry["moves"] + [mv],
                                                 NO_OVERRIDE, f"nodes {nodes}")
                        tokens = reports[-2].split()
                        if errors or tokens[4] != "cp":
                            raise ValueError(reports[-2])
                        print("child", mode, index, name, nodes, mv, -int(tokens[5]))


def same_capture(call):
    for budget in (20_000, 100_000, 400_000, 1_600_000, 6_400_000):
        limit = f"nodes {budget}"
        errors, normal = call(NO_OVERRIDE, limit)
        (a, result), with_promotion = call(7800, limit)
        (b, other), without_promotion = call(7799, limit)
        first, second = parse(a), parse(b)
        first["id"] -= 1
        first["index"] -= 1
        first["mv"] = first["mv"].replace("true", "false")
        if (errors or first != second or result != other or second["reason"] != "floor"
                or second["key"] != 14880753937129380268 or with_promotion != without_promotion):
            raise ValueError((a, b, result, other))
        print("capture", budget, normal[-1], with_promotion[-1], result)


def main():
    _, instrumented, clean, gen3, corrected, output = sys.argv
    parameters = runpy.run_path(ROOT / "direct-screlu-search-activation/activation.py")
    tables = removal()
    modes = [("gen3", Path(gen3), {}), ("direct", Path(corrected), {}),
             ("trial", Path(corrected), parameters["overrides"])]
    inputs = []
    with open(output, "x") as file:
        for index, (coords, moves) in enumerate(cases()):
            for n, (mode, net, params) in enumerate(modes):
                def call(target, limit="nodes 20000"):
                    return search(instrumented, net, params, moves, target, limit)

                errors, expected = search(clean, net, params, moves, NO_OVERRIDE)
                audit, ref = call(0)
                if errors or expected != ref:
                    raise ValueError((mode, coords))
                bins = populations(audit, tables[int(mode != "gen3")])
                checks = replay(call, ref, audit, bins, 33220261214 + index * 100 + n * 10)
                deeper(call, ref, checks)
                counts = {k: len(v) for k, v in bins.items()}
                entry = dict(mode=mode, index=index, coords=coords, moves=moves,
                             counts=counts, checks=checks, observed=ref)
                inputs.append(entry)
                print(json.dumps(entry), file=file, flush=True)
                if mode == "direct" and index == 1:
                    same_capture(call)
    for mode, _, _ in modes:
        report(mode, [r for r in inputs if r["mode"] == mode])
    compare_children(instrumented, modes, inputs)


if __name__ == "__main__":
    main()
