"""Use only previously verified opportunities, always starting with a cold table."""
from collections import Counter
import json
from pathlib import Path
import runpy
import sys


def read(path):
    with path.open() as f:
        return [json.loads(line) for line in f]


def key(row):
    return tuple(row[k] for k in ("run", "pair", "game", "hand"))


def single(search, bin_path, net, position, cap):
    result, = search(bin_path, net, [(position, f"nodes {cap}")], 99999)
    d, unit, value, used, pv = result["depths"][-1]
    assert used <= cap and pv.split()[0] == result["best"]
    assert unit in ("cp", "mate")
    return dict(best=result["best"], depth=d, unit=unit, value=int(value), used=used)


def compare(module, a, b, net, d, out):
    cases = read(d / "verified-deep.jsonl") + read(d / "jcsa/checked65536.jsonl")
    assert len(set(map(key, cases))) == len(cases) == 41
    ref = {(key(x), x["limit"]): x for x in read(d / "normal.jsonl")}
    api = {rule: runpy.run_path(str(file))["search"]
           for rule, file in [("lishogi", module), ("JCSA", d / "jcsa/replay.py")]}
    count = Counter()
    with out.open("x") as log:
        for x in cases:
            name, number, g, hand = key(x)
            root = Path("data/matches") / name
            rule = json.loads((root / "manifest.json").read_bytes())["rules_source"]
            pair = json.loads((root / "pairs" / f"{number:020}.json").read_bytes())
            game = pair["games"][g - 1]
            moves = [r["response"]["usi"] for r in game["turns"]]
            assert moves[hand - 1] == x["actual"] and game["turns"][hand - 1]["side"] == x["actor"]
            position = pair["opening"]["moves"] + moves[:hand - 1]
            proof = x["proved"]["line"][0]
            for cap in (20000, 80000, 400000, 2000000):
                before = single(api[rule], a, net, position, cap)
                after = single(api[rule], b, net, position, cap)
                if rule == "lishogi":
                    r = ref[key(x), cap]
                    if r["net"] == net.stem:
                        assert before == dict(best=r["best"], depth=r["depth"], unit=r["unit"],
                                              value=r["score"], used=r["reached"])
                        count["cold"] += 1
                elif cap == 2000000 and hand == 569:
                    t = read(d / "jcsa/current.jsonl")[1]
                    assert before["best"] == t["best"]
                    assert before["used"] == t["depths"][-1][3]
                row = dict(run=name, rule=rule, pair=number, game=g, hand=hand,
                           cap=cap, proof=proof, before=before, after=after)
                print(json.dumps(row, separators=(",", ":")), file=log, flush=True)
    assert count["cold"] == 13 * 4


def summarize(path):
    groups = {}
    records = read(path)
    assert len(records) == 41 * 4
    for cap in (20000, 80000, 400000, 2000000):
        c = Counter()
        games = {"before": set(), "after": set()}
        for row in records:
            if row["cap"] != cap:
                continue
            c["n"] += 1
            c["changed"] += row["before"]["best"] != row["after"]["best"]
            yes = []
            for name in games:
                result = row[name]
                c[name + "_same"] += result["best"] == row["proof"]
                mate = result["unit"] == "mate" and result["value"] > 0
                if mate:
                    games[name].add(key(row)[:3])
                c[name + "_mate"] += mate
                yes.append(mate)
            c["both"] += all(yes)
        assert c["n"] == 41
        groups[cap] = dict(**c, games={k: len(v) for k, v in games.items()})
    print(json.dumps(groups, indent=2))


if __name__ == "__main__":
    paths = list(map(Path, sys.argv[1:]))
    compare(*paths)
    summarize(paths[-1])
