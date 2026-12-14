"""Check game and defense totals against the raw match files."""
from collections import Counter
import json
from pathlib import Path
from statistics import median
import sys


def rows(path):
    with path.open() as source:
        for line in source:
            yield json.loads(line)


def key(row):
    return row["run"], row["pair"], row["game"]


def compare(folder):
    short = json.loads((folder/"result.json").read_text())
    wins = json.loads((folder/"winning.json").read_text())
    counts = short["overall"]
    per_run = {}
    for run, earlier in short["per_run"].items():
        earlier = Counter(earlier)
        other = Counter(wins["per_run"][run])
        assert earlier["games"] == other["games"] + other["draws"]
        assert earlier["draws"] == other["draws"]
        per_run[run] = [earlier["games"], earlier["turns"], other["positions"],
                        other["misses"], earlier["final_escapes"]]
    forced = wins["overall"]
    moves = counts["turns"] + forced["positions"]
    assert counts["draws"] == forced["draws"]
    assert counts["games"] == forced["games"] + forced["draws"]
    assert counts["final_escapes"] == sum(x[4] for x in per_run.values())
    assert forced["games"] == sum(x["losses"] for x in short["ending"].values() if "losses" in x) + counts["loss_no_turn"]
    actual = 0
    for run in per_run:
        pairs = per_run[run][0]//2 + Counter(short["per_run"][run])["discarded_pairs"]
        for k in range(1,pairs+1):
            path = Path("data/matches",run,"pairs")/f"{k:020}.json"
            data = json.loads(path.read_text())
            assert data["pair_number"] == k
            if data["category"] is not None:
                actual += sum(len(game["turns"]) for game in data["games"])
    assert moves == actual

    amounts = Counter()
    first = {}
    for e in wins["examples"]:
        first.setdefault(key(e), e["remaining"])
        amounts["earlier_wins"] += len(e["choices"])
    if first:
        assert len(first) == forced["missed_games"]
        assert sum(first.values()) == forced["remaining_turns"]
        amounts.update(missed_games=len(first),median_plies=median(first.values()),
                       max_plies=max(first.values()))
    defenses = list(rows(folder/"defense.jsonl"))
    available = [r for r in short["examples"] if r["escape"] is not None]
    assert len(defenses) == len(available) == counts["final_escapes"]
    verified = rows(folder/"continued.jsonl")
    outcomes = Counter()
    lengths = []
    reversals = []
    for d, e in zip(defenses, available, strict=True):
        assert key(d) == key(e) and d["hand"] == e["hand"]
        assert e["escape"] in d["avoid_two"]
        seen = set()
        for label in ("two","four","six"):
            moves_at = d["avoid_"+label]
            assert len(set(moves_at)) == len(moves_at)
            if label != "two":
                assert set(moves_at) <= seen
            amounts[label+"_moves"] += len(moves_at)
            amounts[label+"_games"] += bool(moves_at)
            seen = set(moves_at)
        for mv in d["avoid_six"]:
            for n in (20000,80000):
                play = next(verified)
                assert key(play) == key(d)
                assert play["nodes"] == n and play["hand"] == d["hand"]
                assert play["alternative"] == mv and play["actual"] == e["actual"]
                assert len(play["trace"]) == play["plies"]
                lengths.append(play["plies"])
                outcomes[play["status"]] += 1
                if not play["status"].startswith("win "+play["winner"]+" "):
                    reversals.append({k:v for k,v in play.items() if k!="trace"})
    assert list(verified) == []
    return dict(per_run=per_run, turns=moves, counts=amounts, outcomes=outcomes,
                plies=[min(lengths), median(lengths), max(lengths)], reversals=reversals)


def discarded(path):
    counts = Counter()
    for g in rows(path):
        pair = json.loads((Path("data/matches",g["run"],"pairs")/f"{g['pair']:020}.json").read_text())
        assert pair["category"] is None
        assert pair["games"][g["game"]-1]["termination"]["kind"] == "cutoff"
        assert len(g["examined"]) == g["moves"] == 4096-len(pair["opening"]["moves"])
        counts["games"] += 1
        for m in g["examined"]:
            counts["turns"] += 1
            counts["legal"] += m["legal"]
            for flag in ("win","three","draw"):
                counts[flag] += m[flag] is not None
    return counts


if __name__=="__main__":
    d=Path(sys.argv[1])
    print(json.dumps(dict(lishogi=compare(d), jcsa=compare(d/"jcsa"),
                          cutoff=discarded(d/"cutoffs.jsonl")),indent=2))
