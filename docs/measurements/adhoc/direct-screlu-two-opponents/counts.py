from collections import Counter
from itertools import combinations
import json
from pathlib import Path
import sys

policy = json.loads((Path(__file__).parent / "policy.json").read_bytes())
old = json.loads((Path(sys.argv[1]) / "combined.json").read_bytes())
for plan, runs in [(old, policy["discovery"]), (policy, policy["reused"] + policy["new_runs"])]:
    counts = {a + b: Counter() for a, b in combinations("cug", 2)}
    for i in range(1, 201):
        points = Counter()
        for tag in runs:
            path = Path("data/matches", plan["folders"][tag], "pairs", f"{i:020}.json")
            pair = json.loads(path.read_bytes())
            score = pair["category"]
            if score is None:
                break
            a, b = plan["labels"][tag]
            if a in "jv":
                points[b] += 4 - score
            else:
                points[a] += score
        else:
            assert set(points) == set("cug")
            for (a, b), counter in counts.items():
                diff = points[a] - points[b]
                counter["higher" if diff > 0 else "lower" if diff < 0 else "tie"] += 1
    print(json.dumps(counts))
