"""Measure saturation and time thresholds on saved SPSA iterations and search traces."""
from collections import Counter, defaultdict
from hashlib import sha256
from itertools import permutations
import json
from math import copysign, floor, prod
from pathlib import Path
from statistics import mean
import sys


RUNS = {
    "time-instability-scaling": "8fcb037c1c363ad9cd110c054940ec96fcbca24862a914dcd89bd327ce9935a1",
    "nnue-gen3-search-retune": "49cc672669b14f9a87f4437a7d8bc1c44e1c37eac2b2f418829c0f1f37b8ad7b",
}
TRACE = "4d7509ee73bcc30a59dd9a7685809f6a3389533f778d3b8461ab8c25abad971f"
OLD = (152, 5, 33, 2141, 1351, 462, 84, 2651, 1255, 803, 1752, -788)
GEN = (190, 5, 69, 2003, 2193, 511, 34, 2151, 1373, 646, 1630, -1076)
NAMES = ("IterationRatio StableIterations TimeFallingBase TimeFallingPrevious "
         "TimeFallingIteration TimeReductionIntercept TimeReductionSlope TimeReductionScale "
         "TimeInstabilityBase TimeInstabilitySlope TimeEffortIntercept TimeEffortSlope").split()


def saturation(a, b):
    # The effort ratio runs from zero to one. Truncation preserves monotonicity.
    if min(a, a + b) >= 838:
        return "upper"
    if max(a, a + b) <= 693:
        return "lower"
    return "interior" if b == 0 else "varies"


def inspect_run(folder, expected):
    raw = (folder / "manifest.json").read_bytes()
    if sha256(raw).hexdigest() != RUNS[folder.name]:
        raise ValueError(folder)
    params = json.loads(raw)["settings"]["parameters"]
    indices = [p["name"] for p in params]
    if indices[-13:-1] != NAMES or len(indices) != 103:
        raise ValueError(indices)
    applications = {}
    pair_types, centers, switches = Counter(), Counter(), Counter()
    digest = sha256()
    for k in range(1, 3751):
        encoded = (folder / "iterations" / f"{k:020}.json").read_bytes()
        digest.update(encoded)
        r = json.loads(encoded)
        order = r["application"]
        if r["k"] != k or order in applications or len(r["pairs"]) != 8 or len(r["theta"]) != 103:
            raise ValueError((folder, k))
        theta = tuple(int(copysign(floor(abs(x) + .5), x)) for x in r["theta"][-13:-1])
        centers[saturation(*theta[-2:])] += 1
        masked = 0
        for j, pair in enumerate(r["pairs"]):
            v = pair["values"]
            if v["number"] != 8 * (k - 1) + j + 1:
                raise ValueError((k, j))
            state = []
            for sign in ("plus", "minus"):
                values = v[sign]
                if len(values) != 103:
                    raise ValueError((k, sign))
                a, b = values[-3:-1]
                if type(a) != int or type(b) != int or not 500 <= a <= 2500 or not -2000 <= b <= 500:
                    raise ValueError((k, sign, a, b))
                state.append(saturation(a, b))
            pair_types["/".join(sorted(state))] += 1
            if state[0] == state[1] and state[0] in ("upper", "lower"):
                masked += 1
        switches[masked] += 1
        applications[order] = theta, r["theta"][-3:-1], masked
    if set(applications) != set(range(1, 3751)) or applications[3750][0] != expected:
        raise ValueError((folder, applications[3750]))
    previous = [p["start"] for p in params[-3:-1]]
    shifted = 0
    for order in range(1, 3751):
        _, current, masked = applications[order]
        if masked == 8 and current != previous:
            shifted += 1
        previous = current
    return dict(centers=centers, shifted=shifted, pairs=pair_types, masked_per_update=switches,
                final=applications[3750][0], sha256=digest.hexdigest())


def clamp(x, low, high):
    return min(max(x, low), high)


def factors(p, row, previous, streak, changes):
    _, _, base, a, b, intercept, slope, scale, start, step, _, _ = p
    fall = 1728
    if row["previous"] is not None:
        n = a * (row["previous"] - row["value"]) + b * (row["prior"] - row["value"])
        change = abs(n) // row["pawn"]
        fall = clamp(base + (change if n >= 0 else -change), 576, 1728)
    reduction = clamp(intercept + slope * streak, 629, 1544)
    steady = (1468 + previous) * 1_000_000 // (scale * reduction)
    unstable = start + step * changes // 1024
    # The old coefficients give 838 for every ratio. Use the recorded value for GEN.
    effort = 838 if p == OLD else row["effort"]
    return (fall, steady, unstable, effort, p[0]), reduction


def elapsed_limit(row, weights):
    # Compare exact integer-nanosecond boundaries with no pondering or byoyomi.
    base = row["base"]
    if not 0 < base <= 3_600_000 // 40 + 85 or row["roots"] < 2:
        raise ValueError(row)
    hard = base * 644 // 100
    soft = min(hard, base * prod(weights[:4]) // 10**12)
    ratio = weights[4]
    if row["stable"]:
        return soft * 100_000_000 // ratio
    return min(soft * 1_000_000 - 1, hard * 100_000_000 // ratio)


def trace(path):
    cases = defaultdict(dict)
    counts = Counter()
    digest = sha256()
    # The only search thread reports changes in units of 1024. Its earlier
    # accumulator halves on every iteration. This identifies the next increment.
    state = {}
    with path.open("rb") as f:
        for line in f:
            digest.update(line)
            item = json.loads(line)
            game = item["run"], item["pair"], item["game"]
            role, own = item["role"], item["own"]
            key = game + (role,)
            if own == 1 and key not in state:
                state[key] = 0, 850, 850
            last, prev_o, prev_g = state[key]
            seq = item["iterations"]
            if own != last + 1 or not seq:
                raise ValueError((key, own))
            changes = 0
            best = None
            streak = 0
            for d, r in enumerate(seq, 1):
                streak = streak + 1 if r["best"] == best else 0
                best = r["best"]
                delta = r["change"] - GEN[8] - GEN[9] * (changes // 2) // 1024
                if delta < 0 or delta % GEN[9]:
                    raise ValueError((key, own, d, delta))
                changes = changes // 2 + (delta // GEN[9]) * 1024
                g, red_g = factors(GEN, r, prev_g, streak, changes)
                o, red_o = factors(OLD, r, prev_o, streak, changes)
                scaled = r["base"] * prod(g[:4]) // 10**12
                if r["roots"] == 1:
                    scaled = min(500, scaled)
                if (g[:3] != (r["fall"], r["stability"], r["change"])
                        or not 693 <= r["effort"] <= 838 or r["scaled"] != scaled
                        or (streak >= 4) != r["stable"] or r["depth"] != d):
                    raise ValueError((key, own, d, r, g, red_g))
                counts["depths"] += 1
                r["gen"], r["old"] = g, o
            state[key] = own, red_o, red_g
            cases[game + (own,)][role] = seq
            counts["turns"] += 1
    if digest.hexdigest() != TRACE or len(cases) != 1600 or counts["turns"] != 3200:
        raise ValueError((digest.hexdigest(), len(cases), counts))
    return cases, counts


def decompose(r):
    # Every entry is the last permissible elapsed time in nanoseconds.
    levels = []
    for mask in range(32):
        factors = [r["gen" if mask & (1 << j) else "old"][j] for j in range(5)]
        levels.append(elapsed_limit(r, factors))
    gains = [0] * 5
    for order in permutations(range(5)):
        mask = 0
        for j in order:
            nxt = mask | (1 << j)
            gains[j] += levels[nxt] - levels[mask]
            mask = nxt
    if sum(gains) != 120 * (levels[31] - levels[0]):
        raise ArithmeticError(gains)
    unit = r["base"] * 1_000_000
    return [levels[0] / unit, levels[31] / unit, *(g / (120 * unit) for g in gains)]


def summarize(cases, depth):
    result = {}
    for role in ("candidate", "baseline"):
        values, counts = [], Counter()
        for (_, _, _, own), pair in cases.items():
            if own == 1 or any(len(q) < depth + 2 or q[depth - 1]["roots"] < 2 or
                               any(z["mate"] for z in q[:depth + 2]) for q in pair.values()):
                continue
            row = pair[role][depth - 1]
            effect = decompose(row)
            values.append(effect)
            counts["longer" if effect[1] > effect[0] else
                   "shorter" if effect[1] < effect[0] else "same"] += 1
            bracket = {838: "upper", 693: "lower"}.get(row["effort"], "between")
            counts[bracket] += 1
            counts[bracket + "_changed"] += row["best"] != pair[role][depth + 1]["best"]
        result[role] = dict(count=len(values), events=counts,
                            mean=[mean(c) for c in zip(*values, strict=True)])
    return result


def main(spsa, path):
    reports = {name: inspect_run(spsa / name, expected)
               for name, expected in zip(RUNS, (OLD, GEN), strict=True)}
    cases, check = trace(path)
    layers = {d: summarize(cases, d) for d in (8, 10, 12)}
    print(json.dumps(dict(tuning=reports, check=check, layers=layers), indent=2, sort_keys=True))


if __name__ == "__main__":
    _, source, trace_file = sys.argv
    main(Path(source), Path(trace_file))
