"""Compare all completed iterations on full game histories at equal node limits."""
from hashlib import sha256
import json
from pathlib import Path
import re
import runpy
import sys


def positions(root, count):
    for k in range(1,count+1):
        pair = json.loads((root/"pairs"/f"{k:020}.json").read_text())
        assert pair["category"] is not None and len(pair["games"]) == 2
        assert k == pair["pair_number"]
        for j,game in enumerate(pair["games"],1):
            moves = [m["response"]["usi"] for m in game["turns"]]
            assert len(moves) >= 4
            for share in (1,2,3):
                n = len(moves)*share//4
                yield (k,j,n), pair["opening"]["moves"] + moves[:n]


def search(p, until, moves, canonical, limit):
    print("usinewgame", "position startpos moves "+" ".join(moves), "state", "moves",
          "eval", f"go nodes {limit}", sep="\n", file=p.stdin, flush=True)
    lines = until(p, "bestmove ")
    assert lines[0].startswith("state rules "+canonical+" board ")
    assert lines[0].endswith(" status ongoing")
    legal = lines[1].split()
    assert legal[0] == "moves" and len(legal)>1
    best = lines[-1].split()[1]
    assert best in legal[1:]
    scores = [int(x.split()[3]) for x in lines if x.startswith("info string evaluation ")]
    score, = scores
    iterations = [re.sub(r" nps \d+ time \d+ ", " ", x)
                  for x in lines if x.startswith("info depth ")]
    assert iterations and all(" nps " not in x and " time " not in x for x in iterations)
    assert [int(x.split()[2]) for x in iterations]==list(range(1,len(iterations)+1))
    assert iterations[-1].split(" pv ")[1].split()[0]==best
    nodes = int(iterations[-1].split(" nodes ")[1].split()[0])
    assert 0 < nodes <= limit
    stop, = [x for x in lines if x.startswith("info string stop ")]
    assert stop.split()[-1] in ("nodes","depth")
    raw = "\n".join([lines[0],lines[1],str(score),*iterations,stop,lines[-1]])
    return dict(digest=sha256(raw.encode()).hexdigest(),best=best,depth=len(iterations),
                score=score,nodes=nodes,stop=stop.split()[-1])


def probe(driver, engine, network, count, limit):
    api = runpy.run_path(str(driver))
    checked = 0
    for name in ("direct-screlu-evaluation-corrected-ltc", "direct-screlu-evaluation-jcsa-stc"):
        folder = Path("data/matches",name)
        config = json.loads((folder/"manifest.json").read_text())
        settings = config[network]
        net = Path(dict(settings["options"])["EvalFile"])
        assert sha256(net.read_bytes()).hexdigest() == settings["network_sha256"] == net.stem
        rule = config["rules_source"]
        codes = ",".join(config["canonical_rules"])
        with api["start"](engine, net, rule) as p:
            for (k,j,i),moves in positions(folder,count):
                item = search(p, api["until"], moves, codes, limit)
                print(json.dumps(dict(rule=rule,network=net.stem,pair=k,game=j,after=i,**item),
                                 separators=(",",":")),flush=True)
                checked += 1
    assert checked == count*12


if __name__ == "__main__":
    probe(*map(Path,sys.argv[1:3]),sys.argv[3],*map(int,sys.argv[4:6]))
