"""Search the 190 pre-retreat positions with and without the incentive at rank one."""

import json
import re
import runpy
import sys
from collections import Counter
from hashlib import sha256
from pathlib import Path


def choose(request, p, record, budget, rules):
    black = record["side"] == 0
    assert black == (len(record["moves"]) % 2 == 0)
    request["send"](
        p,
        "position startpos moves " + " ".join(record["moves"]),
        "state",
        "moves",
        "go nodes " + str(budget),
    )
    board, raw, *reply = request["read"](p, "bestmove ")
    assert board.startswith("state rules " + rules + " board ") and board.endswith(
        (" b" if black else " w") + " status ongoing"
    )
    assert raw.startswith("moves ")
    legal = raw.split()[1:]
    first = reply[-1].split()[1]
    assert len(legal) == len(set(legal))
    assert {record["original"], record["alternative"], first} <= set(legal)
    last = [r.split() for r in reply if r.startswith("info depth ")][-1]
    assert last[3] == "score" and last[6] == "nodes" and 0 < int(last[7]) <= budget
    assert last[last.index("pv") + 1] == first
    src = ("7k", "6b")[record["side"]]
    assert record["original"] == ("7k8l", "6b5a")[record["side"]]
    if first == record["original"]:
        kind = "retreat"
    elif first.startswith(src):
        dest = re.fullmatch(r"\d+[a-l]\d+([a-l])", first)
        assert dest
        kind = "advance" if dest[1] == ("i", "d")[record["side"]] else "other_kirin"
    else:
        kind = "other"
    return dict(
        move=first,
        kind=kind,
        depth=int(last[2]),
        nodes=int(last[7]),
        alternative=first == record["alternative"],
    )


def inputs(folder, src, api, tool):
    cfg = json.loads((folder / "search.json").read_bytes())
    records = (src / "turns.jsonl").read_bytes()
    assert sha256(records).hexdigest() == cfg["records"]
    rows = list(map(json.loads, records.splitlines()))
    assert len(set(tuple(r["moves"]) for r in rows)) == len(rows) == 190
    request = runpy.run_path(str(api))
    engine = runpy.run_path(str(tool))["engine"]
    exe = Path("target/match-cache", cfg["engine"], "minase")
    assert (
        sha256(exe.read_bytes()).hexdigest()
        == "ec9183f1bffe0bfc872e97caa071c3b171fd58c3be8916cdc26ea649f56e9c5d"
    )
    sources = dict(source=Path("data/direct-screlu-evaluation"), variant=folder / "variant")
    nets = {}
    for k, parent in sources.items():
        path = parent / (cfg[k] + ".bin")
        assert sha256(path.read_bytes()).hexdigest() == cfg[k]
        nets[k] = ({"net": cfg[k]}, exe, str(path))
    return cfg, rows, request, engine, nets


def study(folder, src, api, tool):
    cfg, rows, request, engine, nets = inputs(folder, src, api, tool)
    summaries = {}
    for budget in cfg["nodes"]:
        values = []
        with (folder / f"roots-{budget}.jsonl").open("x") as out:
            for i, r in enumerate(rows):
                assert r["index"] == i
                item = {"index": i}
                for k, net in nets.items():
                    with engine(request, net, cfg["rules"]) as p:
                        item[k] = choose(request, p, r, budget, cfg["rules"])
                print(json.dumps(item, separators=(",", ":")), file=out, flush=True)
                values.append(item)
        summary = {
            k: dict(
                moves=Counter(r[k]["kind"] for r in values),
                alt=sum(r[k]["alternative"] for r in values),
            )
            for k in nets
        }
        summary["both"] = sum(
            r["source"]["kind"] == r["variant"]["kind"] == "retreat" for r in values
        )
        summary["same"] = sum(r["source"]["move"] == r["variant"]["move"] for r in values)
        summaries[budget] = summary
    print(json.dumps(summaries))


if __name__ == "__main__":
    study(*map(Path, sys.argv[1:]))
