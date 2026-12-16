"""Check the scope, all replayed moves and endings, and the original recorded scores."""
from pathlib import Path
import json
import runpy
import sys


def read(p):
    return json.loads(p.read_bytes())


def inspect(base, config, report, work, ref):
    verify = runpy.run_path(str(base / "direct-screlu-vertical-exchange/paired.py"))["verify"]
    tags = [config["existing"], *config["new_runs"]]
    assert __debug__ and len(tags) == 42 and tags == list(report)
    rows, batch = [], []
    total, games = 0, 0
    for key, data in report.items():
        total += data["turns"]
        if not data["cases"]:
            continue
        location = Path("data/matches") / config["folders"][key]
        manifest = read(location / "manifest.json")
        for case in data["cases"]:
            games += 1
            n, g = case["n"], case["game"]
            pair = read(location / "pairs" / f"{n:020d}.json")
            orig = pair["games"][g-1]
            initial = pair["opening"]["moves"]
            last = initial + [t["response"]["usi"] for t in orig["turns"]]
            zero = [j for j, t in enumerate(orig["turns"], len(initial)+1)
                    if t["evaluation"] is None]
            assert zero == [x["ply"] for x in case["targets"]]
            for event in case["targets"]:
                ply, who = event["ply"], event["player"]
                summary = dict(tag=key, n=n, game=g, ply=ply, player=who, limits=[])
                for limit in (20000, 80000, 1280000):
                    entry = read(work / f"{key}-{n}-{g}-{ply}-{limit}.json")
                    continuation = entry["result"]
                    moves = last[:ply-1] + continuation["moves"]
                    out = continuation["status"]
                    batch.append(json.dumps(dict(moves=moves, rules=",".join(manifest["canonical_rules"]),
                                                 status=out)))
                    if out == "ongoing":
                        assert len(moves) == 4096
                        score = None
                    elif out.startswith("draw "):
                        score = 0.5
                    else:
                        assert out.startswith(("win black ", "win white "))
                        score = int(out.split()[1] == orig["candidate_color"])
                    assert entry["first"] == event["best"] == last[ply-1]
                    assert moves[ply-1] == entry["best"]
                    depth, first = entry["depth"], entry["first_nodes"]
                    if limit == 20000:
                        assert last == moves and not depth and first is None and score == case["primary"]
                        summary["legal"] = entry["legal"]
                    else:
                        assert summary["legal"] == entry["legal"]
                        if depth:
                            assert 20000 < first <= limit
                        else:
                            assert first is None and entry["best"] == entry["first"]
                    summary["limits"].append(dict(depth=depth, nodes=first, best=entry["best"],
                                                  score=score, plies=len(moves), status=out,
                                                  later=len(continuation["depth_zero"])
                                                  if "depth_zero" in continuation else 0))
                small, big = summary["limits"][1:]
                if small["depth"]:
                    assert big["nodes"] == small["nodes"]
                elif big["depth"]:
                    assert big["nodes"] > 80000
                rows.append(summary)
        verify(batch, ref)
        batch.clear()
    assert len(list(work.glob("*.json"))) == 3 * len(rows) > 0
    return dict(turns=total, games=games, targets=rows)


if __name__ == "__main__":
    base, source, report, games, ref = map(Path, sys.argv[1:])
    print(json.dumps(inspect(base, read(source), read(report), games, ref), indent=2))
