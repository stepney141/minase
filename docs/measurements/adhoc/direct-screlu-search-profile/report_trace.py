"""Check each root pass against the uninstrumented bench and count re-searches."""
from collections import Counter
import json
from pathlib import Path
import re
from statistics import median
import sys


def games(prefix):
    inputs = []
    for line in prefix.with_suffix(".games").read_text().splitlines():
        row = json.loads(line)
        status = row["observed"][-2]
        m = re.match(r"info depth 14 score cp (-?\d+) nodes (\d+) pv (\S+)", status)
        if not m or row["observed"][-1].split()[1] != m[3]:
            raise ValueError(status)
        inputs.append(dict(position=row["i"], score=m[1], nodes=m[2], best=m[3]))
    if len(inputs) != 64:
        raise ValueError(len(inputs))
    return load_trace(inputs, prefix.with_suffix(".log"), 14)


def bench(prefix):
    inputs = [dict(t.split("=") for t in line.split()[2:])
              for line in prefix.with_suffix(".bench").read_text().splitlines()
              if line.startswith("info string position=")]
    if len(inputs) != 15:
        raise ValueError(len(inputs))
    if any(x["depth"] != "16" for x in inputs):
        raise ValueError("expected depth 16")
    return load_trace(inputs, prefix.with_suffix(".trace"), 16)


def load_trace(inputs, path, limit):
    moves = []
    done = {}
    passes = []
    depth = 1
    count = 0
    for line in path.read_text().splitlines():
        kind, *row = line.split()
        if kind == "move":
            index, mv, nodes, score, alpha, beta = row
            if int(index) != len(moves):
                raise ValueError(line)
            moves.append((int(nodes), mv, int(score), int(alpha), int(beta)))
            continue
        if kind != "pass":
            raise ValueError(kind)
        it, wd, low, high, raw, mv, n, total = row
        lo, hi, score = map(int, (low, high, raw))
        status = "L" if score <= lo else "H" if score >= hi else "OK"
        count += int(n)
        if (int(it) != depth or int(total) != count or not moves or
                sum(m[0] for m in moves) != int(n) or
                max(moves, key=lambda m: m[2])[1:3] != (mv, score)):
            raise ValueError((line, depth, count, moves[:3], sum(m[0] for m in moves)))
        retry = bool(passes and passes[-1]["depth"] == depth)
        passes.append(dict(depth=depth, wd=int(wd), low=lo, high=hi, score=score,
                           mv=mv, status=status, n=int(n), total=count, moves=moves,
                           retry=retry))
        moves = []
        if status != "OK":
            continue
        pos = inputs[len(done)]
        if depth == limit:
            if (int(pos["score"]) != score or int(pos["nodes"]) != count or pos["best"] != mv
                    or pos["position"] in done):
                raise ValueError((pos, line))
            done[pos["position"]] = passes
            passes = []
            count = 0
            depth = 1
        else:
            depth += 1
    if passes or moves or len(done) != len(inputs):
        raise ValueError("trace incomplete")
    return done


def totals(rows):
    return sum(r["n"] for r in rows)


def report_bench(results):
    focus = "game-4-ply-246"
    for key, group in (("all", results), ("without", [k for k in results if k != focus]),
                       ("focus", [focus])):
        rows = [r for k in group for r in results[k]]
        print(key, len(group), totals(rows), median(totals(results[k]) for k in group),
              Counter(r["status"] for r in rows))
        for label, part in (("depth16", [r for r in rows if r["depth"] == 16]),
                            ("low", [r for r in rows if r["status"] == "L"]),
                            ("high", [r for r in rows if r["status"] == "H"]),
                            ("retry", [r for r in rows if r["retry"]]),
                            ("reduced", [r for r in rows if r["wd"] < r["depth"]])):
            print(label, len(part), totals(part), f"{totals(part) / totals(rows):.3%}")
    for r in results[focus]:
        moves = r["moves"]
        i = next(j for j, m in enumerate(moves) if m[1] == r["mv"])
        print("pass", *(v for k, v in r.items() if k not in ("moves", "retry")),
              len(moves), i + 1, moves[i][0], sorted(moves, reverse=True)[:2])
        before = sum(m[0] for m in moves[:i])
        after = sum(m[0] for m in moves[i + 1:])
        print("rank", r["depth"], r["wd"], r["mv"], i + 1, len(moves), before, moves[i][0], after)
    switches(results, 16, [("all", results), ("without", [k for k in results if k != focus])])


def switches(results, limit, groups):
    for label, group in groups:
        changed = []
        all_deep = 0
        for k in group:
            prev = None
            subtotal = 0
            for r in results[k]:
                if r["depth"] == 1:
                    prev = r["mv"]
                    continue
                all_deep += r["n"]
                subtotal += r["n"]
                if r["status"] != "OK":
                    continue
                if prev != r["mv"]:
                    idx = next(i for i, m in enumerate(r["moves"]) if m[1] == r["mv"])
                    changed.append((idx + 1, subtotal, sum(m[0] for m in r["moves"][:idx])))
                prev = r["mv"]
                subtotal = 0
        ranks, work, earlier = zip(*changed, strict=True)
        print("switch", label, len(changed), "of", len(group) * (limit - 1),
              "rank sum, median", sum(ranks), median(ranks), "all deep", all_deep,
              "changed", sum(work), f"{sum(work) / all_deep:.3%}",
              "before", sum(earlier), f"{sum(earlier) / all_deep:.3%}")


def report_games(results):
    counts = [totals(rows) for rows in results.values()]
    retries = [r for rows in results.values() for r in rows if r["retry"]]
    print("games", len(counts), sum(counts), median(counts), max(counts),
          len(retries), totals(retries), f"{totals(retries) / sum(counts):.3%}")
    pairs = [(i, totals(rows), totals([r for r in rows if r["retry"]]))
             for i, rows in results.items()]
    for label, subset in [("all", pairs), ("without 44", [p for p in pairs if p[0] != 44])]:
        count = sum(y for _, y, _ in subset)
        cost = sum(x for _, _, x in subset)
        print(label, "retries", cost, count, f"{cost / count:.3%}",
              "median", f"{median(x / y for _, y, x in subset):.3%}")
    print("top two by total", sorted(pairs, key=lambda p: p[1], reverse=True)[:2])
    groups = [("all", results)]
    for phase in range(4):
        group = [i for i in results if (i - 1) % 4 == phase]
        groups.append((60 * (phase + 1), group))
    switches(results, 14, groups)


if __name__ == "__main__":
    mode, *files = sys.argv[1:]
    loader, report = {"bench": (bench, report_bench), "games": (games, report_games)}[mode]
    for file in files:
        print(Path(file).name)
        report(loader(Path(file)))
