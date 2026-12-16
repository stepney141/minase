"""Which of the available defenses do the two coefficient sets find from a cold start?"""
from collections import Counter
import json
from pathlib import Path
import runpy
import sys


def rows(path):
    with path.open() as f:
        for line in f:
            yield json.loads(line)


def probe(driver, records, net, engine):
    api = runpy.run_path(str(driver))
    play = runpy.run_path(str(Path(__file__).with_name("continue.py")))
    with api["start"](engine, net) as proc:
        for r in rows(records):
            pair = json.loads((Path("data/matches", r["run"], "pairs") / f'{r["pair"]:020d}.json').read_bytes())
            g = pair["games"][r["game"]-1]
            i = r["hand"]-1
            history = pair["opening"]["moves"] + [t["response"]["usi"] for t in g["turns"][:i]]
            actual = g["turns"][i]["response"]["usi"]
            assert actual not in r["avoid_two"]
            assert set(r["avoid_six"]) <= set(r["avoid_four"]) <= set(r["avoid_two"])
            assert g["termination"]["reason"] == "BareKing"
            for cap in (20000, 80000, 400000, 2000000):
                print("usinewgame", file=proc.stdin)
                assert play["query"](api, proc, history) == "ongoing"
                decision = play["choose"](api, proc, cap)
                mv = decision[0]
                length = [mv in r["avoid_"+name] for name in ("two", "four", "six")]
                yield dict(run=r["run"], pair=r["pair"], game=r["game"], hand=i+1,
                           cap=cap, decision=decision, actual=actual, avoids=length)


def compare(before, after):
    counts = {n: Counter() for n in (20000, 80000, 400000, 2000000)}
    for a, b in zip(rows(before), rows(after), strict=True):
        assert all(a[k] == b[k] for k in ("run", "pair", "game", "hand", "cap", "actual"))
        c = counts[a["cap"]]
        c["n"] += 1
        c["changed"] += int(a["decision"][0] != b["decision"][0])
        for j, label in enumerate(("two", "four", "six")):
            x, y = a["avoids"][j], b["avoids"][j]
            c[label+"_before"] += x
            c[label+"_after"] += y
            c[label+"_both"] += x and y
    assert all(c["n"] == 104 for c in counts.values())
    print(json.dumps(counts, indent=2))


if __name__ == "__main__":
    module, data, net, before, after = map(Path, sys.argv[1:])
    for name, program in (("before", before), ("after", after)):
        with (data/(name+".jsonl")).open("x") as output:
            for trial in probe(module, data/"defense.jsonl", net, program):
                print(json.dumps(trial, separators=(",", ":")), file=output, flush=True)
    compare(data/"before.jsonl", data/"after.jsonl")
