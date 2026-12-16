"""Compare saved predictions with the next recorded move, retaining the same opening pairs."""
from collections import Counter
import json
from pathlib import Path
import sys


def collect(c, turn, rest):
    c["moves"] += 1
    eval_ = turn["evaluation"]
    predicted = turn["ponder"] is not None
    c["predictions"] += predicted
    if predicted is False:
        if not rest:
            c["end"] += 1
        elif eval_ is None:
            c["no_depth"] += 1
        elif eval_["score"]["kind"] != "cp":
            c["mate"] += 1
        elif eval_["depth"] <= 1:
            c["shallow"] += 1
        else:
            c["deep"] += 1
            c["deep_depth"] += eval_["depth"]
            if abs(eval_["score"]["value"]) < 300:
                c["close"] += 1

    if len(rest) != 2:
        return
    reply = rest[0]
    assert reply["side"] != turn["side"]
    assert reply["response"]["kind"] == "move"
    hit = turn["ponder"] == reply["response"]["usi"]
    time = reply["think_time_ns"]
    c["hits"] += hit
    c["reply"] += 1
    c["reply_ns"] += time
    c["hit_ns"] += time * hit
    c["no_prediction_ns"] += time * (not predicted)


def replay(folder, total):
    rows = [{s: Counter() for s in ("all", "early", "late")} for _ in range(2)]
    files = [folder / "pairs" / f"{i:020}.json" for i in range(1, total + 1)]
    valid = 0
    for number, path in enumerate(files, 1):
        pair = json.loads(path.read_text())
        assert pair["pair_number"] == number
        if pair["category"] is None:
            continue
        valid += 1
        for game in pair["games"]:
            turns = game["turns"]
            for i, t in enumerate(turns):
                if t["response"]["kind"] != "move":
                    assert i == len(turns) - 1 and t["ponder"] is None
                    continue
                side = rows[int(t["side"] != game["candidate_color"])]
                for name in ("all", "early" if i < 100 else "late"):
                    collect(side[name], t, turns[i + 1:i + 3])
    return valid, rows


def main(file):
    records = {}
    for line in file.read_text().splitlines():
        name, *numbers = line.split()
        total, valid, side, moves, predictions, illegal, starts, hits = map(int, numbers)
        assert illegal == 0 and starts == predictions
        if name not in records:
            records[name] = replay(Path(name), total)
        count, summary = records[name]
        r = summary[side]["all"]
        assert (valid, moves, predictions, hits) == (count, r["moves"], r["predictions"], r["hits"])
        assert moves - predictions == sum(r[k] for k in ("end", "no_depth", "shallow", "mate", "deep"))
        assert all(r[k] == summary[side]["early"][k] + summary[side]["late"][k] for k in r)
    print(json.dumps(records, indent=2))


if __name__ == "__main__":
    main(Path(sys.argv[1]))
