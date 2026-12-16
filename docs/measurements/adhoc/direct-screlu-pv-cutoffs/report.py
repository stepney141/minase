"""Verify the legality and outcome of the selected move and any reply in the recorded game."""
from collections import Counter
import json
from pathlib import Path
import runpy
import sys


def main(root, engine, data):
    funcs = runpy.run_path(str(Path(__file__).with_name("measure.py")))
    manifest = json.loads((root / "manifest.json").read_text())
    net = Path(dict(manifest["candidate"]["options"])["EvalFile"])
    rows = [json.loads(line) for line in data.read_text().splitlines()]
    cases = {(x["pair"], x["game"], x["turn"]): x for x in rows}
    assert len(cases) == len(rows)
    first = min(k for k, _, _ in cases)
    assert first in (1, 9)
    counts = {"candidate": Counter(), "baseline": Counter()}

    with funcs["engine"](engine, net) as p:
        def ongoing(moves):
            print("position startpos moves " + " ".join(moves), "state",
                  sep="\n", file=p.stdin, flush=True)
            line, = funcs["read_to"](p, "state ")
            assert line.startswith("state rules L1,L2,P0,P3,R1,E1,E3 ")
            return line.endswith(" status ongoing")

        for k in range(first, first + 8):
            pair = json.loads((root / f"pairs/{k:020}.json").read_text())
            for j, game in enumerate(pair["games"], 1):
                print("usinewgame", file=p.stdin)
                moves = pair["opening"]["moves"].copy()
                turns = game["turns"]
                for i, turn in enumerate(turns):
                    x = cases.pop((k, j, i))
                    assert (x["side"] == "candidate") == (turn["side"] == game["candidate_color"])
                    c = counts[x["side"]]
                    c["turns"] += 1
                    c["stop_" + x["stop"]] += 1
                    c["again"] += x["again"] > 0
                    c["recorded"] += turn["ponder"] is not None
                    c["no_depth"] += x["depth"] == 0
                    c["nominal"] += x["depth"]
                    c["window"] += x["window"]
                    c["one"] += x["length"] == 1
                    if first == 9 and x["depth"] >= 2:
                        history = x["history"]
                        c["multiple"] += 1
                        c["nodes"] += history["nodes"]
                        c["last_nodes"] += history["last"]
                        if x["again"] > 0:
                            c["repeated"] += 1
                            c["repeated_last_nodes"] += history["last"]
                            c["repeated_change"] += not history["stable"]
                    same = turn["response"]["usi"] == x["move"]
                    c["same"] += same
                    comparable = same and i+2 < len(turns)
                    if comparable:
                        actual = turns[i+1]["response"]["usi"]
                        c["comparable"] += 1
                        c["comparable_ns"] += turns[i+1]["think_time_ns"]
                    child = moves + [x["move"]]
                    moves.append(turn["response"]["usi"])
                    if not ongoing(child):
                        assert x["prediction"] is None and not comparable
                        c["terminal"] += 1
                        continue
                    if x["prediction"] is not None:
                        assert not x["needed"] and ongoing(child + [x["prediction"]])
                        key, reply = "pv", x["prediction"]
                    elif x["needed"]:
                        assert x["length"] == 1 and x["needed"] <= x["saved"]
                        c["exact"] += 1
                        c["exact_again"] += x["again"] > 0
                        c["exact_high"] += x["high"] > 0
                        c["exact_carry"] += x["carry"] > 0
                        c["exact_unreduced"] += x["depth"] == x["window"]
                        c["exact_deep"] += x["depth"] >= 2
                        c["exact_also_missing"] += turn["ponder"] is None
                        c["exact_depth_equal"] += x["needed"] == x["saved"]
                        if first == 9:
                            assert x["depth"] >= 2
                            c["exact_stable"] += history["stable"]
                            c["exact_last_nodes"] += history["last"]
                            prior = history["previous"]
                            if prior and ongoing(child + [prior]):
                                c["prior"] += 1
                                c["prior_matches_entry"] += prior == x["hint"]
                                c["prior_immediate"] += history["gap"] == 1
                                if comparable:
                                    c["prior_compared"] += 1
                                    c["prior_hits"] += prior == actual
                                    if history["gap"] == 1:
                                        c["immediate_compared"] += 1
                                        c["immediate_hits"] += prior == actual
                        if x["hint"] in ("absent", "illegal"):
                            c[x["hint"]] += 1
                            continue
                        if not ongoing(child + [x["hint"]]):
                            c["would_end"] += 1
                            continue
                        key, reply = "entry", x["hint"]
                    else:
                        c["rest"] += 1
                        c["rest_short"] += x["length"] < 2
                        continue
                    c[key] += 1
                    if comparable:
                        if key == "entry" and turn["ponder"] is None:
                            c["missing_compared"] += 1
                            c["missing_hits"] += actual == reply
                        c[key + "_compared"] += 1
                        c[key + "_hits"] += actual == reply
                        c[key + "_ns"] += (actual == reply) * turns[i+1]["think_time_ns"]
    assert not cases
    for c in counts.values():
        assert c["terminal"] + c["pv"] + c["exact"] + c["rest"] == c["turns"]
        assert c["exact"] == c["entry"] + c["would_end"] + c["illegal"] + c["absent"]
    print(json.dumps(counts, indent=2))


if __name__ == "__main__":
    main(*map(Path, sys.argv[1:]))
