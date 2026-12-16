"""Compare immediate wins with the outcomes of archived games against people."""

import hashlib
import json
import subprocess
import sys
from collections import Counter
from pathlib import Path


def games(data):
    assert (
        hashlib.sha256(data).hexdigest()
        == "d97a62709165749287cba69fc6dd6f6f73472219d60050a0d5f257a504bef831"
    )
    seen = set()
    skipped = Counter()
    selected = []
    for n, raw in enumerate(data.splitlines(), 1):
        g = json.loads(raw)
        assert g["id"] not in seen and g["variant"] == "chushogi"
        seen.add(g["id"])
        if "initialSfen" in g:
            skipped["initial"] += 1
            continue
        users = {k: v["user"] for k, v in g["players"].items()}
        (bot,) = [k for k, v in users.items() if v["id"] == "minase-bot"]
        (other,) = users.keys() - {bot}
        if users[other].get("title") == "BOT":
            skipped["another_bot"] += 1
            continue
        outcome = {bot: "win", other: "loss", None: "draw"}[g.get("winner")]
        moves = g["moves"].split()
        assert moves
        selected.append(
            {
                "line": n,
                "bot": bot,
                "moves": moves,
                "outcome": outcome,
                "status": g["status"],
            }
        )
    print("archive", len(seen), "excluded", dict(skipped), "selected", len(selected))
    return selected


def analyze(src, engine, referee, dest):
    sample = games(Path(src).read_bytes())
    requests = "".join(json.dumps(g) + "\n" for g in sample)
    events = subprocess.check_output([engine], input=requests, text=True)
    observed = Counter()
    counts = Counter()
    results = Counter()
    totals = Counter()
    checks = []
    for g, row in zip(sample, events.splitlines(), strict=True):
        r = json.loads(row)
        assert r["line"] == g["line"]
        bot = g["bot"]
        plies = len(g["moves"])
        assert r["turns"] == (plies + (bot == "sente")) // 2
        totals.update({"turns": r["turns"], "choices": r["choices"], "plies": plies})
        observed[g["status"], g["outcome"], r["end"]] += 1
        if r["end"] != "ongoing":
            assert r["end"].split()[0] == g["outcome"]
        first = {}
        for event in r["events"]:
            ply = event["ply"]
            assert ply % 2 == (bot == "sente")
            played = g["moves"][ply - 1]
            wins = dict(event["wins"])
            assert event["won"] == (played in wins)
            if wins:
                labels = {"any"} | set(wins.values())
                for kind in labels:
                    counts[kind, "won" if event["won"] else "later"] += 1
                    first.setdefault(kind, ply)
            for mv, reason in event["wins"]:
                side = {"sente": "black", "gote": "white"}[bot]
                checks.append(
                    {
                        "rules": "L1,L2,P0,P3,R1,E1,E3",
                        "moves": g["moves"][: ply - 1] + [mv],
                        "status": f"win {side} {reason}",
                    }
                )
            if event["draw"] is not None and g["outcome"] == "loss":
                mv, reason = event["draw"]
                first.setdefault("draw_in_loss", ply)
                checks.append(
                    {
                        "rules": "L1,L2,P0,P3,R1,E1,E3",
                        "moves": g["moves"][: ply - 1] + [mv],
                        "status": f"draw {reason}",
                    }
                )
        for kind, ply in first.items():
            results[kind, g["outcome"], g["status"]] += 1
            totals[kind + "_remaining"] += plies - ply
    if checks:
        answer = subprocess.check_output(
            [referee], input="".join(json.dumps(c) + "\n" for c in checks), text=True
        )
        assert list(map(int, answer.split())) == [
            len(checks),
            sum(len(c["moves"]) for c in checks),
        ]
    with Path(dest).open("x") as f:
        f.write(events)
    print("totals", sorted(totals.items()), "replayed", len(checks))
    print("recorded and replayed outcomes", sorted(observed.items()))
    print("bot turns", sorted(counts.items()))
    print("games", sorted(results.items()))


if __name__ == "__main__":
    analyze(*sys.argv[1:])
