"""Count turns with no completed iteration, and turns stopped at the depth limit."""

import csv
import json
import re
import sys
from collections import Counter, defaultdict
from pathlib import Path


def setting(manifest):
    limit = manifest["candidate"]["limit"]
    if limit != manifest["baseline"]["limit"]:
        raise ValueError("different limits for the players")
    if limit["kind"] == "time" and limit["byoyomi_ms"] == 0:
        name = f'{limit["base_ms"]}+{limit["increment_ms"]}'
    elif limit["kind"] == "fixed" and limit["depth"] is None and limit["nodes"] > 0:
        name = f'nodes={limit["nodes"]}'
    else:
        raise ValueError(limit)
    return name + (" ponder" if manifest["ponder"] else "")


def game_counts(game):
    counts = Counter(games=1, moves=len(game["turns"]))
    streak = longest = 0
    for turn in game["turns"]:
        score, stop = turn["evaluation"], turn["stop_reason"]
        if score is None:
            if turn["completed_time_ms"] is not None or stop == "depth":
                raise ValueError(turn)
            counts["missing"] += 1
            counts["missing_" + stop] += 1
            streak += 1
            longest = max(streak, longest)
        else:
            if score["depth"] < 1 or score["perspective"] != turn["side"]:
                raise ValueError(turn)
            streak = 0
            if stop == "depth":
                if score["depth"] != 256:
                    raise ValueError(turn)
                counts["limit"] += 1
    counts["games_missing"] = int(counts["missing"] > 0)
    counts["games_limit"] = int(counts["limit"] > 0)
    return counts, longest


def half_points(game):
    end = game["termination"]
    match end["kind"]:
        case "cutoff":
            return None
        case "adjudicated_draw":
            return 1
        case "adjudicated_win" if end["winner"] in ("black", "white"):
            return 2 * int(end["winner"] == game["candidate_color"])
        case _:
            raise ValueError(end)


def recorded(measurements, folder, seed):
    """Read the command and the two published counts for this run."""
    path, = measurements.glob(f"*/{folder.name}.md")
    body = path.read_text(encoding="utf-8")
    assert set(re.findall(r"--seed\s+(\d+)", body)) == {str(seed)}, path
    assert set(re.findall(r"--run-dir\s+(?:\S*/)?(data/matches/[\w.-]+)", body)) == {str(folder)}, path
    lines = folder.with_name(folder.name + ".log").read_bytes().splitlines()
    for key, value in (("seed", seed), ("run_dir", folder)):
        values = {line for line in lines if line.startswith(f"{key}: ".encode())}
        assert values == {f"{key}: {value}".encode()}, path

    if folder.name == "direct-screlu-corrected-vs-v340-threads12":
        # The resumed run lists a subtotal for each batch and one combined row.
        result, = re.findall(r"\| 1〜100 \| ([^|]+) \|", body)
        cells, = re.findall(r"ペア数は、順に([0-9、]+)だった。", body)
        bins = [int(v) for v in cells.split("、")]
    else:
        result, = re.findall(r"\| (?:候補の成績|[^|]+の勝敗と得点率) \| ([^、\n]+)、", body)
        cells, = re.findall(r"\| ペンタノミアル度数 \| `(\[[0-9, ]+\])` \|", body)
        bins = json.loads(cells)
    match = re.fullmatch(r"(\d+)勝(\d+)敗(\d+)分", result.replace(",", ""))
    if not match:
        raise ValueError((path, result))
    return list(map(int, match.groups())), bins


def inspect(record, measurements):
    folder = Path(record["run_dir"])
    cfg = json.loads((folder / "manifest.json").read_bytes())
    if record["stdout"] != "seed: " + str(cfg["seed"]):
        raise ValueError(folder)
    kind = setting(cfg)
    counts, runs = defaultdict(Counter), defaultdict(int)
    valid, discarded = int(record["valid"]), int(record["discarded"])
    results, bins = recorded(measurements, folder, cfg["seed"])
    outcomes = Counter()
    distribution = [0] * 5
    missing_score = 0
    boundary_games = []
    numbers = sorted(int(p.stem) for p in (folder / "pairs").glob("*.json"))
    assert numbers[:valid + discarded] == list(range(1, valid + discarded + 1)), folder
    extra = numbers[valid + discarded:]
    for i in range(1, valid + discarded + 1):
        path = folder / "pairs" / f"{i:020}.json"
        pair = json.loads(path.read_bytes())
        games = pair["games"]
        if pair["pair_number"] != i or [g["candidate_color"] for g in games] != ["black", "white"]:
            raise ValueError(path)
        scores = [half_points(g) for g in games]
        excluded = None in scores
        category = None if excluded else sum(scores)
        if category != pair["category"]:
            raise ValueError(path)
        if not excluded:
            outcomes.update(scores)
            distribution[category] += 1
        group = "discarded" if excluded else "valid"
        for j, game in enumerate(games, 1):
            row, longest = game_counts(game)
            if not excluded and row["games_missing"]:
                missing_score += scores[j - 1]
            if row["games_missing"] or row["games_limit"]:
                boundary_games.append([i, j])
            counts[group].update(row)
            runs[group] = max(runs[group], longest)
    if counts["valid"]["games"] != 2 * valid or counts["discarded"]["games"] != 2 * discarded:
        raise ValueError(folder)
    wld = [outcomes[i] for i in (2, 0, 1)]
    assert results == wld and bins == distribution, (folder, wld, distribution)
    return dict(setting=kind, counts=counts, longest=runs, boundary_games=boundary_games,
                wins_losses_draws=wld, distribution=distribution, extra=extra,
                missing_half_points=missing_score)


def report(records, measurements):
    details = {}
    totals = defaultdict(Counter)
    longest = defaultdict(int)
    for row in records:
        name = row["run_dir"]
        if name in details:
            raise ValueError(name)
        result = inspect(row, measurements)
        details[name] = result
        kind = result["setting"]
        totals[kind]["matches"] += 1
        for key, counts in result["counts"].items():
            totals[kind].update(counts)
            totals[kind][key + "_games"] += counts["games"]
        longest[kind] = max(longest[kind], *result["longest"].values())
    counts = (len(details), len({r["stdout"] for r in records}),
              sum(t["valid_games"] for t in totals.values()) // 2,
              sum(t["discarded_games"] for t in totals.values()) // 2,
              sum(len(d["extra"]) for d in details.values()))
    assert counts == (256, 36, 55153, 260, 18), counts
    columns = ("matches", "games", "moves", "missing", "games_missing", "limit")
    table = {k: tuple(c[field] for field in columns) for k, c in totals.items()}
    assert table == {
        "nodes=20000": (198, 79200, 32353726, 90, 50, 92),
        "60000+200": (9, 6240, 3130555, 0, 0, 28),
        "10000+100": (43, 22986, 11204590, 0, 0, 85),
        "nodes=80000": (6, 2400, 1068713, 0, 0, 2),
    }, table
    assert totals["nodes=20000"]["missing_nodes"] == 90
    assert sum(d["counts"]["discarded"]["games_missing"] for d in details.values()) == 0
    return dict(totals=totals, longest=longest, matches=details, sensitivity=sensitivity(details))


def sensitivity(details):
    changed, span = {}, {}
    for name, d in details.items():
        valid = d["counts"]["valid"]
        n = valid["games_missing"]
        if not n:
            continue
        wins, _, draws = d["wins_losses_draws"]
        score = 2 * wins + draws
        games = valid["games"]
        low = score - d["missing_half_points"]
        high = low + 2 * n
        span[name] = 100 * n / games
        if low <= games <= high:
            changed[name] = [n, games, *(50 * v / games for v in (score, low, high))]
    assert len(span) == 35 and max(span.values()) == 0.75, span
    return dict(affected=len(span), max_percent_points=max(span.values()), changes=changed)


if __name__ == "__main__":
    assert __debug__
    _, file, measurements = sys.argv
    with Path(file).open(encoding="utf-8", newline="") as f:
        records = list(csv.DictReader(f, delimiter="\t"))
    print(json.dumps(report(records, Path(measurements)), indent=2))
