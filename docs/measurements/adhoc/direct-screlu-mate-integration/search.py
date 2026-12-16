"""Compare the completed iterations before and after integrating the mate line fix."""
from hashlib import sha256
import json
from pathlib import Path
import runpy
import sys


def positions(rules, lines):
    histories = runpy.run_path(str(lines/"lines.py"))["histories"]
    for name in ("direct-screlu-combined-vs-v350-stc",
                 "direct-screlu-combined-vs-v350-ltc",
                 "direct-screlu-combined-vs-v350-jcsa-stc"):
        folder = Path("data/matches",name)
        meta = json.loads((folder/"manifest.json").read_bytes())
        if meta["rules_source"] != rules:
            continue
        for number in range(1,9):
            pair = json.loads((folder/"pairs"/f"{number:020}.json").read_bytes())
            assert number == pair["pair_number"] and pair["category"] is not None
            for j,g in enumerate(pair["games"],1):
                turns = g["turns"]
                assert len(turns) > 10
                for i in (0,len(turns)//2,len(turns)-5):
                    prefix = pair["opening"]["moves"] + [t["response"]["usi"] for t in turns[:i]]
                    assert turns[i]["side"] == ("black" if len(prefix)%2==0 else "white")
                    yield "sample", (name,number,j,i+1), prefix
    for key,_,moves,_ in histories(lines/"all.tsv",rules):
        yield "mate", key, moves


def main(base, jcsa, original, current, weights):
    assert sha256(weights.read_bytes()).hexdigest() == weights.stem
    for rules,mod in [("lishogi",base/"direct-screlu-resignation"),("JCSA",jcsa)]:
        replay = runpy.run_path(str(mod/"replay.py"))
        which = {"lishogi":"L1,L2,P0,P3,R1,E1,E3","JCSA":"L0,P0,R1,E0"}[rules]
        for source,key,moves in positions(rules,base/"direct-screlu-mate-lines"):
            for limit in (20000,400000):
                before,after = [replay["search"](exe,weights,[(moves,"nodes "+str(limit))],99999)[0]
                                for exe in (original,current)]
                assert before["state"].startswith("state rules "+which+" board ")
                assert before == after, (key, before, after)
                assert 0 < after["depths"][-1][3] <= limit
                print(json.dumps(dict(source=source,key=key,rules=rules,limit=limit,
                                      best=after["best"],depth=after["depths"][-1][:4],
                                      digest=sha256(json.dumps(before,sort_keys=True).encode()).hexdigest())),
                      flush=True)


if __name__ == "__main__":
    main(*map(Path,sys.argv[1:]))
