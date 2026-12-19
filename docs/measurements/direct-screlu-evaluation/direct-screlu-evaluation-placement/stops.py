"""Check depth reports and stop reasons, split by pair number for the matched short tests."""
from collections import Counter
import json
from pathlib import Path
import sys


def check(runs):
    for name in runs:
        root = Path("data/matches", name)
        for first in (1, 101):
            result = {"candidate": Counter(), "baseline": Counter()}
            counts = Counter()
            for i in range(first, first+100):
                pair = json.loads((root / "pairs" / f"{i:020}.json").read_text())
                if pair["pair_number"] != i:
                    raise ValueError(i)
                if pair["category"] is None:
                    counts["discarded"] += 1
                    continue
                counts["valid"] += 1
                for game in pair["games"]:
                    for turn in game["turns"]:
                        role = "candidate" if game["candidate_color"] == turn["side"] else "baseline"
                        if not turn["evaluation"]:
                            result[role]["missing"] += 1
                        result[role]["all"] += 1
                        result[role][turn["stop_reason"]] += 1
            print(name, first, counts)
            for role, c in result.items():
                print(role, c, f"{100*c['hard']/c['all']:.3f}%")
        print()


if __name__ == "__main__":
    check(sys.argv[1:])
