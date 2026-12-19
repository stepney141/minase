"""Test the actual decision and cold-search decisions against all legal replies."""
from collections import defaultdict
import json
from pathlib import Path
import runpy
import subprocess
import sys


def rows(path):
    with path.open() as f:
        return [json.loads(s) for s in f]


def key(r):
    return tuple(r[k] for k in ("run", "pair", "game", "hand"))


def cases(d):
    verified = rows(d/"verified-deep.jsonl") + rows(d/"jcsa/checked65536.jsonl")
    moves = defaultdict(dict)
    for r in rows(d/"coefficient.jsonl"):
        item = moves[key(r)]
        assert r["cap"] not in item
        item[r["cap"]] = r
    assert len(moves) == len(verified) == len(set(map(key, verified))) == 41
    for r in verified:
        names = defaultdict(list)
        names[r["actual"]].append("played")
        items = moves[key(r)]
        assert set(items) == {20000, 80000, 400000, 2000000}
        for cap, item in items.items():
            assert item["proof"] == r["proved"]["line"][0]
            for version in ("before", "after"):
                names[item[version]["best"]].append(version + str(cap))
        yield r, names


def outcomes(api, solve, p, history, move, actor, budget):
    send, read = api["send"], api["read"]
    pos = history + [move]
    send(p, "usinewgame", "position startpos moves " + " ".join(pos), "state")
    state, = read(p, "state ")
    if not state.endswith(" status ongoing"):
        end = state.split(" status ")[1]
        return {"result": "win" if end.startswith("win " + actor + " ") else "refuted",
                "terminal": end}
    send(p, "moves")
    legal, = read(p, "moves ")
    replies = legal.split()[1:]
    assert replies and len(replies) == len(set(replies))
    result = {}
    for reply in replies:
        post = pos + [reply]
        send(p, "usinewgame", "position startpos moves " + " ".join(post), "state")
        text, = read(p, "state ")
        if text.endswith(" status ongoing"):
            answer = solve(p, api, post, "any", budget)
            assert answer["status"] in ("mate", "nomate", "unknown")
            assert answer["visits"] <= budget
        else:
            answer = {"status": text.split(" status ")[1]}
        result[reply] = answer
    labels = set(x["status"] for x in result.values())
    other = {s for s in labels if s not in ("mate", "unknown")
             and not s.startswith("win " + actor + " ")}
    verdict = "refuted" if other else "unknown" if "unknown" in labels else "win"
    return dict(result=verdict, defenses=result)


def main(module, solver, engine, net, d, first, last, out):
    selected = list(cases(d))[first-1:last]
    assert 1 <= first <= last <= 41 and len(selected) == last-first+1
    with out.open("x") as f:
        for i, (r, names) in enumerate(selected, first):
            run, n, g, h = key(r)
            home = Path("data/matches", run)
            pair = json.loads((home/"pairs"/f"{n:020}.json").read_bytes())
            game = pair["games"][g-1]
            line = [t["response"]["usi"] for t in game["turns"]]
            assert r["actor"] == game["turns"][h-1]["side"] != game["termination"]["winner"]
            assert r["actual"] == line[h-1]
            history = pair["opening"]["moves"] + line[:h-1]
            rules = json.loads((home/"manifest.json").read_bytes())["rules_source"]
            assert rules in ("lishogi", "JCSA")
            api = runpy.run_path(str(module if rules == "lishogi" else d/"jcsa/replay.py"))
            solve = runpy.run_path(str(solver if rules == "lishogi" else d/"jcsa/verify.py"))["solve"]
            with subprocess.Popen([engine, "--protocol", "usi"], stdin=subprocess.PIPE,
                                  stdout=subprocess.PIPE, text=True) as p:
                try:
                    api["setup"](p, net, 99999, 4)
                    for move, labels in names.items():
                        test = outcomes(api, solve, p, history, move, r["actor"], 1000000)
                        if "played" in labels:
                            assert line[h] in test["defenses"]
                            if (run, n, g, h) == ("direct-screlu-evaluation-placement-corrected",80,1,719):
                                assert test["defenses"] == rows(d/"focus.jsonl")[0]["defenses"]
                            if rules == "JCSA" and h == 569:
                                assert test["defenses"] == rows(d/"jcsa/current.jsonl")[0]["defenses"]
                        point = dict(index=i, run=run, pair=n, game=g, hand=h, rule=rules,
                                     move=move, labels=labels, reply=line[h],
                                     proof=r["proved"]["line"][0], **test)
                        print(json.dumps(point, separators=(",", ":")), file=f, flush=True)
                finally:
                    if p.poll() is None:
                        api["send"](p, "quit")
                    if p.wait(timeout=20):
                        raise RuntimeError(p.returncode)
            print(i, run, n, g, h, len(names), flush=True)


if __name__ == "__main__":
    main(*map(Path, sys.argv[1:6]), *map(int, sys.argv[6:8]), Path(sys.argv[8]))
