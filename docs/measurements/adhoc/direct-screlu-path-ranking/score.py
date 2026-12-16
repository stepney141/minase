"""Read both endpoint positions of each paired trajectory with one frozen network."""

import json
import re
import runpy
import sys
from hashlib import sha256
from pathlib import Path

HERE = Path(__file__).resolve().parent
PLAN = json.loads((HERE / "design.json").read_bytes())


def endpoints(games):
    exclude = set()
    for i in range(400):
        items = [json.loads((games / f"{i:03}-{k}.json").read_bytes()) for k in "GC"]
        pair = i // 2 + 1
        assert items[0]["start"] == items[1]["start"]
        assert items[0]["start"]["key"] == [pair, i % 2 + 1]
        for k, item in zip("GC", items, strict=True):
            assert item["idx"] == i and item["network"] == k
            assert item["start"]["rules"] == PLAN["rules"]
            if item["status"] != "ongoing":
                exclude.add(pair)
                assert not item["after"] and i == 176 and k == "G"
        if pair in PLAN["exclude"]:
            continue
        for item in items:
            start = item["start"]
            assert start["side"] == 1 - i % 2
            moves = start["moves"] + item["segment"]
            assert len(moves) == 120 + start["side"] and len(item["segment"]) == 60
            assert set(item["after"]) == {"G", "C"}
            yield item, dict(moves=moves, side=start["side"], rules=start["rules"])
    assert sorted(exclude) == PLAN["exclude"]


def score(api, process, moves, nodes):
    api["send"](process, "moves", f"go nodes {nodes}")
    legal, *trace, last = api["read"](process, "bestmove ")
    best = last.split()[1]
    assert legal.startswith("moves ") and best in legal.split()[1:]
    depth, unit, raw = 0, None, None
    for line in trace:
        if not line.startswith("info depth "):
            continue
        match = re.fullmatch(
            r"info depth (\d+) score (cp|mate) ([+-]?\d+) nodes (\d+) nps \d+ time \d+ pv (.+)",
            line,
        )
        assert match, line
        d, unit, raw, used, pv = match.groups()
        assert int(d) == depth + 1 and 0 < int(used) <= nodes
        depth = int(d)
        assert pv.split()[0] in legal.split()[1:]
        assert abs(int(raw)) < (29000 if unit == "cp" else 1000)
    if depth:
        assert pv.split()[0] == best
    else:
        assert trace == ["info string stop nodes"]
    return dict(best=best, depth=depth, unit=unit, raw=raw)


def run(base, games, archive, fixed, destination, labels):
    assert __debug__
    api = runpy.run_path(str(base / "direct-screlu-resignation/replay.py"))
    engine = runpy.run_path(str(base / "direct-screlu-vertical-exchange/choose.py"))[
        "engine"
    ]
    evaluate = runpy.run_path(str(base / "direct-screlu-static-adjustment/measure.py"))[
        "evaluate"
    ]
    binary = Path("target/match-cache") / PLAN["program"] / "minase"
    assert sha256(binary.read_bytes()).hexdigest() == PLAN["sha256"]
    assert PLAN["threads"] == 1 and PLAN["hash_mb"] == 32 and PLAN["nodes"] == 20000
    rows = list(endpoints(games))
    assert len(rows) == 796
    assert labels and len(set(labels)) == len(labels)
    for name in labels:
        digest = PLAN["networks"][name]
        net = (fixed if name in PLAN["fixed"] else archive) / (digest + ".bin")
        assert sha256(net.read_bytes()).hexdigest() == digest
        cfg = (dict(net=digest), str(binary), str(net.resolve()))
        arch = "u" if name in PLAN["direct"] else "g"
        with (destination / (name + ".jsonl")).open("x") as out:
            for item, position in rows:
                with engine(api, cfg, PLAN["rules"]) as p:
                    state, fields = evaluate(api, p, position, arch)
                    result = score(api, p, position["moves"], PLAN["nodes"])
                if name in {"c", "g"}:
                    assert result["best"] == item["after"][name.upper()]["moves"][0]
                print(
                    json.dumps(
                        dict(
                            idx=item["idx"],
                            path=item["network"],
                            state=state,
                            fields=fields,
                            search=result,
                        ),
                        separators=(",", ":"),
                    ),
                    file=out,
                )
        print(name, len(rows), flush=True)


if __name__ == "__main__":
    run(*map(Path, sys.argv[1:6]), sys.argv[6:])
