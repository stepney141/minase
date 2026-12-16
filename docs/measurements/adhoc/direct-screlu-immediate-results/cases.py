"""Replay the saved order of play up to each immediate win or drawing alternative."""

import json
import subprocess
import sys
from collections import Counter
from pathlib import Path


def cases(scan, name):
    work = Path("data/matches", name)
    rules = ",".join(json.loads((work / "manifest.json").read_bytes())["canonical_rules"])
    with (scan / (name + ".jsonl")).open() as src:
        for line in src:
            row = json.loads(line)
            events = [e for e in row["incidents"] if e["win"] or e["draw"]]
            if not events:
                continue
            pair, game = row["number"], row["game"]
            saved = json.loads((work / "pairs" / f"{pair:020}.json").read_bytes())
            side = saved["games"][game - 1]
            played = saved["opening"]["moves"] + [t["response"]["usi"] for t in side["turns"]]
            assert len(played) == row["plies"] and row["outcome"] == side["termination"]
            previous = set()
            for e in events:
                at = e["ply"] - 1
                assert e["move"] == played[at]
                for purpose in ("win", "draw"):
                    if not e[purpose]:
                        continue
                    move, reason = e[purpose]
                    mover = e["side"]
                    label = f"win {mover}" if purpose == "win" else "draw"
                    check = dict(
                        rules=rules, moves=played[:at] + [move], status=f"{label} {reason}"
                    )
                    outcome = row["outcome"]
                    result = outcome["kind"]
                    if result == "adjudicated_win":
                        result = "win" if mover == outcome["winner"] else "loss"
                    who = "candidate" if mover == row["candidate"] else "baseline"
                    key = (purpose, mover)
                    details = [name, pair, game, who, result, at + 1, e["move"], move, reason]
                    yield check, key not in previous, details, row["plies"] - at - 1
                    previous.add(key)


def main(scan, referee, names):
    assert len(set(names)) == len(names)
    turns, games, after = Counter(), Counter(), Counter()
    examples = []
    with subprocess.Popen([referee], stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True) as p:
        lines = plies = 0
        for name in names:
            for rec, first, details, delay in cases(scan, name):
                kind = rec["status"].split()[0]
                result = details[4]
                k = f"{kind}-{result}"
                turns[k] += 1
                if first:
                    games[k] += 1
                    after[k] += delay
                    if result in ("loss", "cutoff", "adjudicated_draw"):
                        examples.append(details)
                print(json.dumps(rec, separators=(",", ":")), file=p.stdin)
                lines += 1
                plies += len(rec["moves"])
        p.stdin.close()
        report = p.stdout.read()
        assert p.wait() == 0 and report.split() == [str(lines), str(plies)]
    print(json.dumps(dict(turns=turns, games=games, after=after, examples=examples, plies=plies)))


if __name__ == "__main__":
    main(Path(sys.argv[1]), Path(sys.argv[2]), sys.argv[3:])
