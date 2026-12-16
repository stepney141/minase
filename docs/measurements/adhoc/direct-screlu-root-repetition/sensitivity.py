"""Score sensitivity to changing games with a +29742 report followed by a reply."""

import json
import runpy
import sys
from collections import Counter
from pathlib import Path


def measure(api, folder, count):
    read = api["read"]
    manifest = read(folder / "manifest.json")
    assert "R1" in manifest["canonical_rules"] and not manifest["ponder"]
    flags = Counter()
    clean = []
    all_scores = []
    counts = []
    wdl = Counter()
    for n in range(1, count + 1):
        pair = read(folder / "pairs" / f"{n:020d}.json")
        assert pair["pair_number"] == n
        games = pair["games"]
        assert [g["candidate_color"] for g in games] == ["black", "white"]
        scores = [api["score"](g) for g in games]
        if None in scores:
            assert pair["category"] is None
            continue
        assert pair["category"] == 2 * sum(scores)
        marked = False
        for leg, (game, score) in enumerate(zip(games, scores, strict=True), 1):
            hit = set()
            turns = game["turns"]
            for j, turn in enumerate(turns):
                ev = turn["evaluation"]
                if ev is None or ev["score"] != {"kind": "cp", "value": 29742}:
                    continue
                assert ev["perspective"] == turn["side"]
                if j + 1 == len(turns):
                    flags["last"] += 1
                    continue
                assert turns[j + 1]["response"]["kind"] == "move"
                role = "candidate" if turn["side"] == game["candidate_color"] else "baseline"
                flags[role] += 1
                hit.add(role)
                counts.append([n, leg, j, role])
            if hit:
                marked = True
                flags["games"] += 1
                for role in hit:
                    earned = score if role == "candidate" else 1 - score
                    wdl[(role, earned)] += 1
            all_scores.append((score, bool(hit)))
        if not marked:
            clean.extend(scores)
    total = len(all_scores)
    assert total and clean
    bounds = [sum(x if not hit else end for x, hit in all_scores) / total for end in (0, 1)]
    return {
        "wdl": [sum(x == s for x, _ in all_scores) for s in (1, 0.5, 0)],
        "score": sum(x for x, _ in all_scores) / total,
        "marked_games": flags["games"],
        "last_turns": flags["last"],
        "bounds": bounds,
        "retained_pairs": len(clean) // 2,
        "retained_score": sum(clean) / len(clean),
        "moves": {role: flags[role] for role in ("candidate", "baseline")},
        "mover_wdl": {
            role: [wdl[role, x] for x in (1, 0.5, 0)] for role in ("candidate", "baseline")
        },
        "cases": counts,
    }


if __name__ == "__main__":
    assert __debug__
    base = Path(sys.argv[1])
    api = runpy.run_path(str(base / "direct-screlu-starting-material/report.py"))
    runs = api["read"](Path(__file__).with_name("runs.json"))
    assert len(set(x[0] for x in runs.values())) == len(runs) == 71
    print(json.dumps({
        name: measure(api, Path("data/matches") / folder, count)
        for name, (folder, count) in runs.items()
    }, indent=2))
