"""Compare each proven opportunity with normal play from an empty hash table."""
from collections import Counter
import json
from pathlib import Path
import runpy
import sys


def probes(module, engine, source):
    search = runpy.run_path(str(module))["search"]
    for raw in source.read_text().splitlines():
        case = json.loads(raw)
        folder = Path("data/matches", case["run"])
        manifest = json.loads((folder/"manifest.json").read_text())
        pair = json.loads((folder/"pairs"/f"{case['pair']:020}.json").read_text())
        game = pair["games"][case["game"]-1]
        turn = case["hand"]-1
        played = game["turns"][turn]
        assert played["side"] == case["actor"]
        assert played["response"]["usi"] == case["actual"]
        assert played["side"] != game["termination"].get("winner")
        player = "candidate" if played["side"] == game["candidate_color"] else "baseline"
        network = manifest[player]
        net = Path(dict(network["options"])["EvalFile"])
        assert net.stem == network["network_sha256"]
        pre = pair["opening"]["moves"]+[r["response"]["usi"] for r in game["turns"][:turn]]
        observed = played["evaluation"]["score"]
        for n in (20000, 80000, 400000, 2000000):
            result, = search(engine, net, [(pre, f"nodes {n}")], 99999)
            d, unit, s, used, pv = result["depths"][-1]
            assert 0 < used <= n
            first = [r[3] for r in result["depths"] if r[1]=="mate" and int(r[2])>0]
            yield dict(run=case["run"], pair=case["pair"], game=case["game"], hand=case["hand"],
                       actor=case["actor"], net=net.stem, actual=case["actual"], recorded=observed,
                       proven=case["proved"]["line"][0], limit=n, best=result["best"], depth=d,
                       unit=unit, score=int(s), reached=used, first=first[:1], pv=pv)


def summarize(lines):
    seen = set()
    count = Counter()
    for item in lines:
        k = item["run"],item["pair"],item["game"],item["hand"]
        n = item["limit"]
        assert (k,n) not in seen
        seen.add((k,n))
        count[n, "probed"] += 1
        count[n, "matches_proof"] += item["best"] == item["proven"]
        count[n, "matches_record"] += item["best"] == item["actual"]
        count[n, "reports_mate"] += item["unit"] == "mate" and item["score"] > 0
        count[n, "ever_reports_mate"] += bool(item["first"])
    assert len(seen) == 39*4
    for key in sorted(count):
        print(*key, count[key], file=sys.stderr)


if __name__ == "__main__":
    output = []
    for sample in probes(*map(Path, sys.argv[1:])):
        print(json.dumps(sample, separators=(",",":")), flush=True)
        output.append(sample)
    summarize(output)
