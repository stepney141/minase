"""Re-score a game at its first missed one-move win and retain both colors of each pair."""

from collections import Counter
import json
from pathlib import Path
import sys
from statistics import mean

HERE = Path(__file__).resolve().parent


def read(p):
    return json.loads(p.read_bytes())


def score(game):
    end = game["outcome"]
    if end["kind"] == "cutoff":
        return None
    if end["kind"] == "adjudicated_draw":
        return 0.5
    assert end["kind"] == "adjudicated_win"
    return int(end["winner"] == game["candidate"])


def rates(games):
    assert len(games) == 400
    complete = [
        (x + y) / 2
        for x, y in zip(games[::2], games[1::2], strict=True)
        if x is not None and y is not None
    ]
    return {
        "pairs": len(complete),
        "score": mean(complete),
        "all": mean(x if x is not None else 0.5 for x in games),
    }


def evaluate(work, key, design, counts):
    name = design["names"][key]
    assert name == counts["name"] and counts["pairs"] == design["pairs"] == 200
    folder = Path("data/matches") / name
    spec = read(folder / "manifest.json")
    assert spec["mode"] == {"kind": "elo"} and spec["canonical_rules"] == design["rules"].split(",")
    assert spec["max_ply"] == design["limit"] == 4096 and not spec["ponder"]
    for role in ["candidate", "baseline"]:
        assert spec["engine_threads"][role] == 1 and spec["hash_mb"][role] == design["hash"]
        assert spec[role]["limit"] == dict(
            kind="fixed", depth=None, nodes=80000 if key == "d58" else 20000
        )
    original = []
    adjusted = []
    examples = []
    first = Counter()
    for i, raw in enumerate((work / (name + ".jsonl")).read_bytes().splitlines()):
        row = json.loads(raw)
        assert [row["number"], row["game"]] == [i // 2 + 1, i % 2 + 1]
        actual = score(row)
        original.append(actual)
        alt = next((e for e in row["incidents"] if e["win"]), None)
        if alt is None:
            adjusted.append(actual)
            continue
        actor = int(alt["side"] == row["candidate"])
        adjusted.append(actor)
        result = (
            "cap"
            if actual is None
            else "draw"
            if actual == 0.5
            else "win"
            if actor == actual
            else "loss"
        )
        first[result] += 1
        if result != "win":
            examples.append(
                [
                    row["number"],
                    row["game"],
                    alt["ply"],
                    "candidate" if actor else "baseline",
                    result,
                    alt["move"],
                    *alt["win"],
                ]
            )
    assert first == counts["first"]
    return {
        "observed": rates(original),
        "adjusted": rates(adjusted),
        "cases": examples,
        "first": first,
        "missed": counts["totals"]["missed"],
    }


def main(work, counts):
    design = read(HERE / "study.json")
    runs = {}
    sections = {}
    for label, keys in design["groups"].items():
        rows = [
            json.loads(line) for line in (counts / (label + ".counts")).read_bytes().splitlines()
        ]
        totals = Counter()
        outcomes = Counter()
        reasons = Counter()
        for k, r in zip(keys, rows, strict=True):
            assert k not in runs
            runs[k] = evaluate(work, k, design, r)
            totals.update(r["totals"])
            outcomes.update(r["first"])
            reasons.update(r["reasons"])
        check = read(counts / (label + ".verification"))
        assert sum(reasons.values()) == totals["missed"]
        assert sum(v for k, v in check["turns"].items() if k.startswith("win-")) == totals["missed"]
        sections[label] = dict(totals=totals, first=outcomes, reasons=reasons, turns=check["turns"])
    assert set(runs) == set(design["names"])
    return dict(groups=sections, runs=runs)


if __name__ == "__main__":
    print(json.dumps(main(*map(Path, sys.argv[1:])), indent=2, allow_nan=False))
