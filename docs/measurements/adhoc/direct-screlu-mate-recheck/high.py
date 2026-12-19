"""Compare the two solvers on the same complete pairs at 134,217,728 visits."""

import json
import runpy
import sys
from pathlib import Path


def check(base, previous, folder):
    compare = runpy.run_path(str(Path(__file__).with_name("compare.py")))
    load = runpy.run_path(str(base / "direct-screlu-move-limit/compare.py"))["load"]
    before = load(previous / "round-134217728.jsonl")
    after = load(folder / "patched-134217728.jsonl")
    assert before.keys() == after.keys()
    assert all(
        old[field] == after[k][field]
        for k, old in before.items()
        for field in ("candidate", "turns", "tested", "result")
    )
    compare["verify"](after, folder / "patched-134217728-verified.jsonl")
    old_mates = compare["keys"](before)
    new_mates = compare["keys"](after)
    for row, answers in ((old_mates, after), (new_mates, before)):
        for key in row:
            record = answers[key[:3]]
            if key[-1] not in {p["hand"] for p in record["found"]}:
                assert record["unknown"]
                if "open" in record:
                    assert key[-1] in {n for n, _ in record["open"]}

    def group_summary(games):
        return dict(
            **compare["tally"](games),
            candidate_open=sum(
                sum(r["unknown"].values())
                for r in games.values()
                if r["unknown"] and r["candidate"] != r["result"]["winner"]
            ),
            games_open=sum(bool(r["unknown"]) for r in games.values()),
        )

    outcome = dict(
        old=group_summary(before),
        new=group_summary(after),
        new_mates=sorted(new_mates - old_mates),
        missing=sorted(old_mates - new_mates),
        changed=[
            [k[1], k[2], row["unknown"], after[k]["open"]]
            for k, row in before.items()
            if row["unknown"] != after[k]["unknown"]
        ],
    )
    if folder.name == "d25":
        complete = load(folder / "original-134217728.jsonl")
        compare["verify"](complete, folder / "original-134217728-verified.jsonl")
        assert {
            k: {f: v for f, v in r.items() if f != "open"} for k, r in complete.items()
        } == before
        outcome["differing_hands"] = [
            [k[1], k[2], n, x.get(n), y.get(n)]
            for k in before
            for x, y in [(dict(complete[k]["open"]), dict(after[k]["open"]))]
            for n in sorted(x.keys() | y.keys())
            if x.get(n) != y.get(n)
        ]
    return outcome


if __name__ == "__main__":
    print(json.dumps(check(*map(Path, sys.argv[1:])), indent=2))
