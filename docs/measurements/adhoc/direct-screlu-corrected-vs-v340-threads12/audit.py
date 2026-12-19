"""Recount both runs separately and together. No timing calibration is performed."""
from collections import Counter
from math import log10, sqrt
import json
from pathlib import Path
import sys


def count(path, start, end):
    scores = Counter()
    reasons = Counter()
    bins = [0] * 5
    rejected = []
    for i in range(start, end + 1):
        pair = json.loads((path / "pairs" / f"{i:020d}.json").read_text())
        assert pair["pair_number"] == i and len(pair["games"]) == 2
        games = pair["games"]
        assert {g["candidate_color"] for g in games} == {"black", "white"}
        assert all(g["termination"]["kind"] in ("adjudicated_win", "adjudicated_draw", "cutoff")
                   for g in games)
        if any(g["termination"]["kind"] == "cutoff" for g in games):
            assert pair["category"] is None
            rejected.append(i)
            continue
        total = 0
        for game in games:
            t = game["termination"]
            score = 1 if t["kind"] == "adjudicated_draw" else 2 * (t["winner"] == game["candidate_color"])
            scores[score] += 1
            total += score
            reasons[t["reason"]] += 1
        assert total == pair["category"]
        bins[total] += 1
    n = sum(bins)
    assert n == end - start + 1 - len(rejected)
    p = (scores[2] + scores[1] / 2) / (2 * n)
    width = 1.96 * sqrt(sum(b * (x / 4 - p) ** 2 for x, b in enumerate(bins))) / n
    estimate = [400 * log10(q / (1 - q)) for q in (p, p - width, p + width)]
    return dict(valid=n, excluded=rejected, wins=scores[2], draws=scores[1], losses=scores[0],
                counts=bins, reasons=reasons, score=p, elo=estimate)


def main(d):
    m, inv, s = [json.loads((d / (stem + ".json")).read_text())
                 for stem in ("manifest", "invocations", "summary")]
    assert not s["invocation_active"]
    assert all(x["target_pairs"] == 100 for x in inv)
    assert len({x["runner"]["sha256"] for x in inv}) == 1
    assert m["mode"] == {"kind": "elo"} and m["seed"] == 6813013000000
    assert m["rules_source"] == "lishogi" and m["concurrency"] == 1
    assert m["engine_threads"] == {"candidate": 12, "baseline": 12}
    assert m["hash_mb"] == {"candidate": 2048, "baseline": 2048}
    assert len(list((d / "pairs").glob("*.json"))) == 100
    for lo, hi in ((1, 86), (87, 100), (1, 100)):
        print(lo, hi, json.dumps(count(d, lo, hi)))


if __name__ == "__main__":
    main(Path(sys.argv[1]))
