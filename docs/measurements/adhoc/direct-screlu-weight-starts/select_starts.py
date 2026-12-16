"""Compare weights after applying the existing opening exclusions to all records."""

import json
import runpy
import sys
from collections import Counter
from hashlib import sha256
from pathlib import Path
from statistics import mean


def summarize(pairs):
    complete = [x for p in pairs if None not in p for x in p]
    return {
        "complete": len(complete) // 2,
        "score": mean(complete),
        "bounds": [mean(u if x is None else x for p in pairs for x in p) for u in (0, 1)],
        "wdl": [complete.count(v) for v in (1, 0.5, 0)],
    }


def compare(plan, source, cache, tag):
    folder = Path("data/matches") / plan["folders"][tag]
    read = source["read"]
    m = read(folder / "manifest.json")
    assert m["seed"] == plan["seed"] and m["rules_source"] == "lishogi" and m["max_ply"] == 4096
    assert m["mode"]["kind"] == "elo" and m["ponder"] is False
    for role in ("candidate", "baseline"):
        assert m[role]["limit"]["kind"] == "fixed" and m[role]["limit"]["nodes"] == 20000
        assert m["engine_threads"][role] == 1 and m["hash_mb"][role] == 256
    assert len(list((folder / "pairs").glob("*.json"))) == 200
    groups = {"kept": [], "excluded": []}
    actual = Counter()
    for n, start in cache.items():
        p = read(folder / "pairs" / f"{n:020d}.json")
        assert n == p["pair_number"] and p["opening"] == start["prefix"]
        games = p["games"]
        assert [g["candidate_color"] for g in games] == ["black", "white"]
        values = [source["score"](g) for g in games]
        assert p["category"] == (None if None in values else 2 * sum(values))
        group = "excluded" if any(start["categories"]) else "kept"
        groups[group].append(values)
        for g in games:
            t = g["turns"][0]
            move = t["response"]["usi"]
            assert t["side"] == start["color"] and move in start["gains"]
            if start["gains"][move] >= plan["threshold"]:
                assert start["categories"][1]
                actual["candidate" if t["side"] == g["candidate_color"] else "baseline"] += 1
    return {
        "all": summarize(groups["kept"] + groups["excluded"]),
        "kept": summarize(groups["kept"]),
        "excluded": summarize(groups["excluded"]),
        "gain": [actual["candidate"], actual["baseline"]],
    }


def load_data(base, path):
    source = runpy.run_path(str(base / "direct-screlu-starting-material/report.py"))
    plan = source["read"](Path(__file__).parent / "scope.json")
    assert __debug__ and sha256(path.read_bytes()).hexdigest() == plan["source"]
    starts = source["read"](path)[str(plan["seed"])]
    cache = {int(i): v for i, v in starts.items()}
    assert set(cache) == set(range(1, 201))
    assert sum(any(v["categories"]) for v in cache.values()) == 27
    assert sum(v["categories"][1] for v in cache.values()) == 26
    assert len(set(plan["folders"].values())) == len(plan["folders"]) == 60
    return plan, source, cache


if __name__ == "__main__":
    p, api, board = load_data(*map(Path, sys.argv[1:]))
    print(json.dumps({k: compare(p, api, board, k) for k in p["folders"]}, indent=2))
