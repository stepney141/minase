"""Compare completed iterations on the same recorded positions and live clock values."""
from collections import Counter
import json
from pathlib import Path
import re
import runpy
from statistics import mean
import subprocess
import sys


def inputs(run, network, base, increment):
    path = Path("data/matches", run)
    manifest = json.loads((path / "manifest.json").read_text())
    limit = dict(kind="time", base_ms=base, increment_ms=increment, byoyomi_ms=0)
    if (manifest["rules_source"] != "lishogi" or manifest["ponder"]
            or manifest["candidate"]["network_sha256"] != network.stem
            or any(manifest[k]["limit"] != limit for k in ("candidate", "baseline"))):
        raise ValueError(run)
    advance = runpy.run_path("scripts/match/clock_budget_stats.py")["advance_clock"]
    for i in range(1, 9):
        pair = json.loads((path / "pairs" / f"{i:020}.json").read_text())
        if pair["pair_number"] != i or len(pair["games"]) != 2:
            raise ValueError(i)
        for j, game in enumerate(pair["games"], 1):
            moves = pair["opening"]["moves"].copy()
            color = game["candidate_color"]
            clock = dict(black=base * 1_000_000, white=base * 1_000_000)
            own = 0
            for turn in game["turns"]:
                side = turn["side"]
                if side == color:
                    own += 1
                    if own in (35, 101):
                        b = clock["black"] // 1_000_000
                        w = clock["white"] // 1_000_000
                        clock_args = f"btime {b} wtime {w} binc {increment} winc {increment} byoyomi 0"
                        yield dict(pair=i, game=j, own=own, color=color, position=" ".join(moves),
                                   clock=clock_args)
                moves.append(turn["response"]["usi"])
                clock[side], late = advance(clock[side], turn["think_time_ns"],
                                            increment * 1_000_000, 0)
                if late:
                    raise ValueError((i, j, len(moves)))
            if own < 101:
                print("ended", run, i, j, own, file=sys.stderr)


def search(exe, net, case, legacy, params):
    commands = ["usi", "setoption name RuleSet value lishogi",
                "setoption name Threads value 1", "setoption name USI_Hash value 256",
                "setoption name ResignValue value 99999", f"setoption name EvalFile value {net}"]
    if legacy:
        commands.extend(f"setoption name Tune_{k} value {v}" for k, v in params["overrides"].items())
    commands.extend(["isready", "usinewgame", "position startpos moves " + case["position"],
                     "go " + case["clock"], ""])
    p = subprocess.run([exe, "--protocol", "usi"], input="\n".join(commands), timeout=120,
                       capture_output=True, text=True, check=True)
    declared = {k: tuple(map(int, (v, lo, hi))) for k, v, lo, hi in re.findall(
        r"^option name Tune_(\w+) type spin default (-?\d+) min (-?\d+) max (-?\d+)$",
        p.stdout, re.M)}
    lines = p.stdout.splitlines()
    if (declared != params["current"] or p.stderr or "error" in p.stdout.lower()
            or f"info string network_sha256 {net.stem}" not in lines or "readyok" not in lines):
        raise ValueError((case, p.stderr, lines[-5:]))
    pv = [re.sub(r" nps \d+ time \d+ ", " ", line)
          for line in lines if line.startswith("info depth ") and " nps " in line]
    if not pv or [int(v.split()[2]) for v in pv] != list(range(1, len(pv) + 1)):
        raise ValueError((case, lines[-5:]))
    best, = (s.split()[1] for s in lines if s.startswith("bestmove "))
    stop, = (s.split()[3] for s in lines if s.startswith("info string stop "))
    return dict(legacy=legacy, stop=stop, best=best, pv=pv)


def measure(exe, source, net, short, long):
    params = runpy.run_path(source)
    for run, base, inc in ((short, 10000, 100), (long, 60000, 200)):
        for n, case in enumerate(inputs(run, net, base, inc)):
            order = [False, True, True, False] if n % 2 == 0 else [True, False, False, True]
            results = [search(exe, net, case, legacy, params) for legacy in order]
            print(json.dumps(dict(run=run, case=case, results=results)), flush=True)


def summarize(data):
    rows = [json.loads(line) for line in Path(data).read_text().splitlines()]
    for run in dict.fromkeys(r["run"] for r in rows):
        cases = [r for r in rows if r["run"] == run]
        if not cases:
            raise ValueError(run)
        changed, different, noise, within = [], [], [], []
        for row in cases:
            common = min(len(r["pv"]) for r in row["results"])
            current, old = [[r for r in row["results"] if r["legacy"] == legacy]
                            for legacy in (False, True)]
            for a, b in (current, old):
                noise.append(a["best"] != b["best"])
            for j in range(common):
                if any(a["pv"][j] != b["pv"][j] for a, b in (current, old)):
                    within.append(j + 1)
                    break
                if current[0]["pv"][j] != old[0]["pv"][j]:
                    changed.append(j + 1)
                    break
            different.extend(a["best"] != b["best"] for a, b in zip(current, old, strict=True))
        print(run, len(cases), "first differing iteration", Counter(changed),
              "within-group disagreement first", Counter(within),
              "best changed across", sum(different), len(different),
              "within", sum(noise), len(noise))
        for field, pattern in (("score", r" score (.*?) nodes "), ("nodes", r" nodes (\d+) "), ("pv", r" pv (.*)$")):
            changes = 0
            for row in cases:
                values = [re.search(pattern, v["pv"][0])[1] for v in row["results"]]
                if values[0] != values[3] or values[1] != values[2]:
                    raise ValueError(field)
                changes += values[0] != values[1]
            print("depth 1", field, changes)
        for legacy in (False, True):
            searches = [v for r in cases for v in r["results"] if v["legacy"] == legacy]
            print("legacy", legacy, "mean depth", mean(len(v["pv"]) for v in searches),
                  Counter(v["stop"] for v in searches))


if __name__ == "__main__":
    if sys.argv[1] == "measure":
        _, _, exe, source, net, short, long = sys.argv
        measure(exe, source, Path(net), short, long)
    elif sys.argv[1] == "summarize":
        summarize(sys.argv[2])
    else:
        raise ValueError(sys.argv)
