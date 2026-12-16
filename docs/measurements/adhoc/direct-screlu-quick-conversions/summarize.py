"""Compare recorded wins with the first opportunity to force a win in three plies."""

import json
import runpy
import sys
from collections import Counter
from pathlib import Path

import numpy as np


def inspect(r, item, prefix, label):
    result = item[label]
    length = result["turns"]
    assert r["turns"] == length
    separate = [[], []]
    previous = 0
    for turn, choice, limit, chosen in r["proofs"]:
        assert previous < turn <= length and choice
        assert limit in (1, 3) and chosen in (None, 1, 3)
        assert chosen != 1 or (turn == length and limit == 1)
        previous = turn
        separate[(turn - 1) % 2].append((turn, limit, chosen))
    leader, trailing = separate
    win = result["score"] == 1
    loss = result["score"] == 0
    end = 4096 - prefix
    assert length <= end
    out = Counter(nodes=r["nodes"], turns=length)
    for h in (100, 300, 600, 4096):
        stop = min(end, h)
        credit = win and length <= stop
        possible = any(turn + limit - 1 <= stop for turn, limit, _ in leader)
        out[f"win_{h}"] = int(credit)
        out[f"proof_{h}"] = int(possible)
        out[f"either_{h}"] = int(credit or possible)
    for side, events, won in (("leader", leader, win), ("trailing", trailing, loss)):
        within = [(t, k, c) for t, k, c in events if t + k - 1 <= end]
        missed = [t for t, k, c in within if c is None or t + c - 1 > end]
        immediate = [t for t, k, c in within if k == 1 and c != 1]
        out[f"{side}_available"] = len(within)
        out[f"{side}_missed"] = len(missed)
        out[f"{side}_missed_games"] = int(bool(missed))
        out[f"{side}_skipped_one"] = len(immediate)
        out[f"{side}_skipped_one_games"] = int(bool(immediate))
        out[f"{side}_no_win_with_chance"] = int(not won and bool(within))
        if not won and within:
            assert missed or result["cutoff"]
    if leader and trailing:
        out["both"] = 1
        out["leader_first"] = int(leader[0][0] < trailing[0][0])
    return out


def summarize(dest, records, leads, nodes):
    spec = json.loads((records / "design.json").read_bytes())
    play = runpy.run_path(str(records / "play.py"))
    intervals = runpy.run_path(str(records / "contrasts.py"))["intervals"]
    source = play["records"](spec, leads, 1)
    scores = json.loads((records / f"items-1-{nodes}.json").read_bytes())
    assert len(scores) == len(source) == 391
    stats = {}
    issues = []
    groups = {}
    for label in play["labels"](spec, 1, nodes):
        rows = []
        with (dest / f"{nodes}-{label}.jsonl").open() as file:
            for i, (orig, r, item) in enumerate(
                zip(source, map(json.loads, file), scores, strict=True)
            ):
                key, limit, which = r["key"]
                assert key == orig["key"] == item["key"] and nodes == limit and which == label
                assert orig["rules"] == item["rules"] and orig["cluster"] == item["cluster"]
                if label == "both":
                    groups.setdefault(tuple(item["cluster"]), []).append(i)
                counts = inspect(r, item, len(orig["moves"]), label)
                if counts["leader_no_win_with_chance"] or counts["trailing_no_win_with_chance"]:
                    issues.append(
                        dict(
                            index=i,
                            key=key,
                            label=label,
                            proofs=r["proofs"],
                            status=item[label]["status"],
                        )
                    )
                rows.append(counts)
        stats[label] = rows
    totals = {}
    for name, rules in (
        ("all", None),
        ("lishogi", "L1,L2,P0,P3,R1,E1,E3"),
        ("JCSA", "L0,P0,R1,E0"),
    ):
        subset = [i for i, r in enumerate(scores) if rules is None or r["rules"] == rules]
        assert len(subset) == {"all": 391, "lishogi": 190, "JCSA": 201}[name]
        totals[name] = {}
        for k, rows in stats.items():
            total = Counter()
            for i in subset:
                total.update(rows[i])
            assert total["win_4096"] == sum(scores[i][k]["score"] == 1 for i in subset)
            assert total["either_4096"] - total["win_4096"] == total["leader_no_win_with_chance"]
            totals[name][k] = total
    columns = {}
    for tag in ("win", "either"):
        for limit in (100, 300, 600, 4096):
            field = f"{tag}_{limit}"
            columns[field] = np.array(
                [a[field] - b[field] for a, b in zip(stats["both"], stats["release"], strict=True)]
            )
    paired = intervals(groups, columns)
    return dict(totals=totals, paired=paired, issues=issues)


if __name__ == "__main__":
    print(json.dumps(summarize(*map(Path, sys.argv[1:4]), int(sys.argv[4])), allow_nan=False))
