"""Summarize independent checks of moves in positions with a forced checking win."""

import json
import sys
from collections import Counter
from pathlib import Path


def main(folder):
    obj = json.loads((folder / "summary.json").read_bytes())
    cases = {tuple(r["key"]): r for r in obj["cases"]}
    assert len(cases) == obj["checking"]["mate"]
    labels = {"played"} | {
        role + str(n) for role in ("candidate", "baseline") for n in (20000, 80000, 400000, 2000000)
    }
    counts = Counter()
    for line in (folder / "outcomes.jsonl").read_bytes().splitlines():
        r = json.loads(line)
        k = tuple(r["key"])
        item = cases[k]
        results = item.setdefault("choices", {})
        for label in r["labels"]:
            assert label not in results
            results[label] = [r["move"], r["result"]]
            counts[label + "_" + r["result"]] += 1
        if "played" in r["labels"]:
            assert item["actual"] == r["move"]
            proof = r["shortest"]
            assert proof["status"] == "mate"
            item["proof"] = proof["shortest"]
            item["line"] = proof["line"]
            if "defenses" in r:
                item["responses"] = Counter(x["status"] for x in r["defenses"].values())
                item["reply"] = r["reply"]
                answer = r["defenses"][r["reply"]]["status"]
                if "again" in r:
                    assert answer == "unknown"
                    answer = r["again"]["status"]
                item["after"] = answer
            else:
                item["after"] = r["terminal"]
    for case in cases.values():
        assert set(case["choices"]) == labels
        del case["shortest"]
    print(json.dumps(dict(**obj, verified=counts)))


if __name__ == "__main__":
    main(Path(sys.argv[1]))
