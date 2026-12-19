"""Report search scores on consecutive turns and static scores on identical positions."""
import argparse
import hashlib
import json
import subprocess
from pathlib import Path
from statistics import mean, median


def evaluate(command, options, positions):
    lines = ["usi", "setoption name USI_Hash value 1", *options, "isready"]
    for moves in positions:
        lines.extend(["position startpos moves " + " ".join(moves), "eval"])
    run = subprocess.run(command, input="\n".join([*lines, "quit", ""]), text=True,
                         capture_output=True, check=True)
    output = run.stdout.splitlines()
    errors = [line for line in output if "error" in line.lower()]
    if errors or "readyok" not in output or run.stderr:
        raise ValueError((command, errors, run.stderr))

    def values(field):
        result = [int(s.split()[3]) for s in output if s.startswith("info string " + field + " ")]
        if len(result) != len(positions):
            raise ValueError((command, field, len(result), len(positions)))
        return result

    total = values("evaluation")
    if options:
        linear = [p / f for p, f in zip(values("psqt"), values("fv-scale"), strict=True)]
    else:
        if any(abs(x) == 28_999 for x in total):
            raise ValueError("cannot recover linear part after clipping")
        linear = [s - d for s, d in zip(total, values("nonlinear"), strict=True)]
    return total, linear


def games(path):
    for file in sorted((path / "pairs").glob("*.json")):
        pair = json.loads(file.read_text())
        if pair["category"] is None:
            continue
        for game in pair["games"]:
            t = game["termination"]
            if t["kind"] == "adjudicated_win":
                score = int(t["winner"] == game["candidate_color"])
            elif t["kind"] == "adjudicated_draw":
                score = 0.5
            else:
                raise ValueError((file, t))
            yield pair["opening"]["moves"], game["turns"], game["candidate_color"], score


def clocks(records, limit):
    for role in (True, False):
        stats = []
        for _, turns, candidate, _ in records:
            ms = limit["base_ms"]
            for ply, turn in enumerate(turns):
                if (candidate == turn["side"]) != role:
                    continue
                ev = turn["evaluation"]
                if ev["perspective"] != turn["side"] or ev["bound"] != "exact":
                    raise ValueError(ev)
                think = turn["think_time_ns"] / 1e6
                ms += limit["increment_ms"] - think
                stats.append((ply, ev["depth"], think, ms, turn["stop_reason"] == "hard"))
        for start in (0, 100):
            subset = [row[1:] for row in stats if row[0] >= start]
            print("candidate" if role else "baseline", start, len(subset),
                  *(round(mean(col), 5) for col in zip(*subset, strict=True)))


def compare(path, engines, net):
    manifest = json.loads((path / "manifest.json").read_text())
    first, second = manifest["candidate"], manifest["baseline"]
    if first["limit"] != second["limit"] or first["limit"] != {
        "kind": "time", "base_ms": 10000, "increment_ms": 100, "byoyomi_ms": 0
    } or first["network_sha256"] != hashlib.sha256(net.read_bytes()).hexdigest():
        raise ValueError(path)
    rules = ",".join(manifest["canonical_rules"])
    records = list(games(path))
    print(path.name, len(records))
    clocks(records, first["limit"])
    for n in (40, 80, 120, 200):
        pairs, positions, labels = [], [], []
        for opening, turns, candidate, score in records:
            if len(turns) < n + 2:
                continue
            cp = {turn["side"] == candidate: turn["evaluation"]["score"]["value"]
                  for turn in turns[n:n+2] if turn["evaluation"]["score"]["kind"] == "cp"}
            if len(cp) == 2:
                pairs.append((cp[True], cp[False], score))
            if score != 0.5:
                positions.append(opening + [turn["response"]["usi"] for turn in turns[:n]])
                ours = candidate == turns[n]["side"]
                labels.append((ours, score if ours else 1 - score))
        print(n, "both", len(pairs), sum(a >= 300 and b >= 300 for a, b, _ in pairs))
        for index in (0, 1):
            scores = [p[2] if index == 0 else 1-p[2] for p in pairs if p[index] >= 300]
            print(">=300", index, len(scores), sum(scores))
        options = ["setoption name RuleSet value " + rules, "setoption name EvalFile value " + str(net)]
        original = evaluate([engines[0], "--protocol", "usi"], options, positions)
        for name, command, settings in (
            ("gen3", [engines[1], "--protocol", "usi"], options),
            ("v260", [engines[2], "--protocol", "usi", "--rules", rules], []),
            ("corrected", [engines[3], "--protocol", "usi", "--rules", rules], []),
        ):
            total, linear = evaluate(command, settings, positions)
            if name == "gen3" and original != (total, linear):
                raise ValueError("Gen3 evaluations differ across versions")
            for role in (None, True, False):
                rows = [(s, l, y) for s, l, (r, y) in zip(total, linear, labels, strict=True)
                        if role is None or role == r]
                won = [s for s, _, y in rows if y]
                lost = [s for s, _, y in rows if not y]
                area = mean(int(a > b) + 0.5 * (a == b) for a in won for b in lost)
                print(name, role, len(won), len(lost), round(area, 4), median(won), median(lost),
                      round(mean(s for s, _, _ in rows), 1), round(mean(l for _, l, _ in rows), 1))


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("--engines", type=Path, nargs=4, required=True)
    parser.add_argument("--net", type=Path, required=True)
    parser.add_argument("matches", type=Path, nargs="+")
    args = parser.parse_args()
    for match in args.matches:
        compare(match, args.engines, args.net)
