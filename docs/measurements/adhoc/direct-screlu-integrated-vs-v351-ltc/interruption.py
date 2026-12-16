"""Audit the interrupted series without editing or resuming its records."""

import json
import subprocess
import sys
from pathlib import Path


def read(file):
    return json.loads(file.read_bytes())


def role_score(game):
    term = game["termination"]
    a = game["candidate_color"]
    if term["kind"] == "adjudicated_win":
        return int(term["winner"] == a) * 2
    assert term["kind"] == "forfeit" and term["reason"] == "timeout"
    return int(term["loser"] != a) * 2


def check(old, new, program):
    before, after = [read(d / "manifest.json") for d in (old, new)]
    prev = before["baseline"]["options"].pop()
    next_net = after["baseline"]["options"].pop()
    assert prev[0] == next_net[0] == "EvalFile" and prev[1] != next_net[1]
    assert (
        Path(prev[1]).name == Path(next_net[1]).name == after["baseline"]["network_sha256"] + ".bin"
    )
    assert before == after and read(old / "invocations.json") == read(new / "invocations.json")
    all_bins = [0] * 5
    clean = [0] * 5
    failed = []
    seen = []
    n = 0
    max_gap = [0.0, 0.0]
    for file in sorted((old / "pairs").glob("*.json")):
        pair = read(file)
        index = pair["pair_number"]
        seen.append(index)
        assert len(pair["games"]) == 2 and file.name == f"{index:020d}.json"
        assert sum(map(role_score, pair["games"])) == pair["category"]
        all_bins[pair["category"]] += 1
        ok = True
        for j, game in enumerate(pair["games"], 1):
            assert game["candidate_color"] == ("black" if j == 1 else "white")
            for turn in game["turns"]:
                if turn["completed_time_ms"] is None:
                    continue
                who = int(turn["side"] != game["candidate_color"])
                gap = turn["think_time_ns"] / 1e6 - turn["completed_time_ms"]
                max_gap[who] = max(max_gap[who], gap)
                n += 1
            if game["termination"]["kind"] == "forfeit":
                ok = False
                assert not game["turns"] and game["termination"]["loser"] == "black"
                assert (
                    game["baseline_cpu_time_ns"] is None and game["baseline_peak_rss_bytes"] is None
                )
                failed.append([index, j, game["wall_time_ns"] / 1e9])
        if ok:
            clean[pair["category"]] += 1
        repeat = read(new / "pairs" / file.name)
        for key in ("pair_number", "pair_seed", "opening"):
            assert pair[key] == repeat[key]
        for a, b in zip(pair["games"], repeat["games"], strict=True):
            for key in ("candidate_seed", "baseline_seed", "candidate_color"):
                assert a[key] == b[key]
    assert seen == list(range(1, 73)) + [74] and sum(clean) == 70
    assert [s[:2] for s in failed] == [[71, 2], [72, 2], [74, 2]]
    result = dict(timeouts=failed, moves_with_times=n, max_gap_ms=max_gap)
    for name, bins in (("saved", all_bins), ("without_timeouts", clean)):
        llr = subprocess.check_output([program, *map(str, bins)], text=True)
        result[name] = dict(counts=bins, llr=float(llr))
    print(json.dumps(result, allow_nan=False))


if __name__ == "__main__":
    check(*map(Path, sys.argv[1:]))
