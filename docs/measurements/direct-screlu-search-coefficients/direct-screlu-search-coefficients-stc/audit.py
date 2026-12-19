"""Recompute the sequential test and bound the score if every discarded pair was counted."""
import json
from math import fsum, log
from pathlib import Path
import sys


def likelihood(histogram):
    # Maximize the constrained multinomial likelihood by bisection.
    counts = [max(n, 0.001) for n in histogram]

    def fit(mean):
        delta = [i / 4 - mean for i in range(5)]
        lo, hi = -1 / delta[-1], -1 / delta[0]
        for _ in range(55):
            x = (lo + hi) / 2
            if fsum(n * z / (1 + x*z) for n, z in zip(counts, delta, strict=True)) > 0:
                lo = x
            else:
                hi = x
        return [1 + x*z for z in delta]

    h0, h1 = fit(0.5), fit(1 / (1 + 10 ** (-10 / 400)))
    return fsum(n * log(p/q) for n, p, q in zip(counts, h0, h1, strict=True))


def points(game):
    end = game["termination"]
    if end["kind"] == "cutoff":
        return None
    if end["kind"] == "adjudicated_draw":
        return 1
    assert end["kind"] == "adjudicated_win"
    assert end["winner"] in ("black", "white")
    return 2 * int(end["winner"] == game["candidate_color"])


def audit(run):
    base = Path("data/matches") / run
    m = json.loads((base/"manifest.json").read_bytes())
    assert m["mode"] == dict(kind="gsprt", h0_elo=0, h1_elo=10, alpha=.05, beta=.05)
    assert m["max_ply"] == 4096
    status = json.loads((base/"summary.json").read_bytes())
    assert not status["interrupted"] and not status["invocation_active"]
    lines = base.with_suffix(".log").read_text().splitlines()

    def last(name):
        prefix = name + ": "
        return next(x[len(prefix):] for x in reversed(lines) if x.startswith(prefix))

    summary = dict(x.split("=") for x in last("summary").split())
    assert summary["mode"] == "gsprt"
    n = int(summary["pairs"])
    hist = [0] * 5
    llr = 0.
    minimum, maximum = 0, 0
    discarded = {}
    wall = [0, 0]
    win = [0, 0, 0]
    for i in range(1, n+1):
        assert abs(llr) < log(19)
        p = json.loads((base/"pairs"/f"{i:020}.json").read_bytes())
        assert p["pair_number"] == i
        assert [g["candidate_color"] for g in p["games"]] == ["black", "white"]
        score = list(map(points, p["games"]))
        wall[int(None in score)] += sum(g["wall_time_ns"] for g in p["games"])
        known = sum(s for s in score if s is not None)
        minimum += known
        maximum += known + 2 * score.count(None)
        if None in score:
            assert p["category"] is None
            discarded[i] = score
            for g, s in zip(p["games"], score, strict=True):
                if s is None:
                    assert len(p["opening"]["moves"]) + len(g["turns"]) == 4096
            continue
        assert p["category"] == known
        hist[known] += 1
        for s in score:
            win[s] += 1
        llr = likelihood(hist)
    assert hist == json.loads(last("pentanomial"))
    assert sum(hist) == int(summary["valid_pairs"]) > 0
    assert len(discarded) == int(summary["discarded_pairs"])
    assert abs(llr - float(last("llr"))) < 2e-7
    decision = ("H1" if llr > 0 else "H0") if abs(llr) >= log(19) else "pending"
    assert decision == last("decision")
    return dict(run=run, pairs=n, ldw=win, histogram=hist, llr=llr, decision=decision,
                rate=(win[2]+.5*win[1])/sum(win), discarded=discarded,
                rate_bounds=[minimum/(4*n), maximum/(4*n)],
                game_seconds=[x/1e9 for x in wall])


if __name__ == "__main__":
    for run in sys.argv[1:]:
        print(json.dumps(audit(run)))
