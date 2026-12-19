"""Compare the last two missed chances with reproducible prior search state."""

import json
import runpy
import sys
from hashlib import sha256
from pathlib import Path


def run(folder, source, trade, base):
    protocol = json.loads((folder / "warm.json").read_bytes())
    data = json.loads((folder / "exception-results.json").read_bytes())
    design = json.loads((folder / "design.json").read_bytes())
    tools = runpy.run_path(str(folder / "play.py"))
    rows = tools["records"](design, source, 0)
    key = json.loads((folder / "exception.json").read_bytes())["key"]
    (case,) = [r for r in rows if r["key"] == key]
    path = case["moves"]
    sample = data["follow"][0]
    assert len(path) == 580 and sample["nodes"] == 20000 and sample["first"] == "free"
    assert len(sample["moves"]) == 20 and sample["status"] == "win white royal-capture"
    api = runpy.run_path(str(base / "direct-screlu-resignation/replay.py"))
    engine = runpy.run_path(str(trade / "choose.py"))["engine"]
    solve = runpy.run_path(str(base / "direct-screlu-checking-wins/verify.py"))["solve"]
    verify = runpy.run_path(str(base / "direct-screlu-mate-lines/lines.py"))["verify"]

    def build(name):
        a = tools["settings"](name)["candidate"]
        meta = a["identity"]
        ((k, net),) = a["options"]
        exe = Path("target/match-cache", meta["hash"], "minase")
        assert k == "EvalFile" and meta["args"] == []
        assert sha256(exe.read_bytes()).hexdigest() == meta["sha256"]
        assert sha256(Path(net).read_bytes()).hexdigest() == a["network_sha256"]
        return ({"net": a["network_sha256"]}, exe, net)

    normal = build(key[0])
    current = build("direct-screlu-integrated-vs-v351-ltc")
    assert normal[0] == current[0]
    history = path + sample["moves"]
    records = []
    for hand in [595, 597]:
        item = data["trace"][hand - 581]
        assert item["hand"] == hand and item["move"] == history[hand - 1]
        queried = []
        for nodes in protocol["limits"]:
            for keep in (False, True):
                with engine(api, normal, case["rules"]) as p:
                    if keep:
                        for i in range(580, hand - 1, 2):
                            replay = api["query"](p, history[:i], "nodes 20000")
                            assert replay["best"] == history[i]
                    q = api["query"](p, history[: hand - 1], "nodes " + str(nodes))
                    if not keep and nodes in (20000, 80000):
                        assert q["depths"][-1] == item[str(nodes)]
                    if keep and nodes == 20000:
                        assert q["best"] == item["move"]
                    assert q["best"] == q["depths"][-1][4].split()[0]
                    queried.append(dict(kept=keep, nodes=nodes, last=q["depths"][-1]))
        positions = {"root": history[: hand - 1]}
        if hand == 597:
            for row in queried:
                mv = row["last"][-1].split()[0]
                positions[mv] = history[: hand - 1] + [mv]
        probes = {}
        for k, prefix in positions.items():
            with engine(api, current, case["rules"]) as p:
                actor = ("black", "white")[len(prefix) % 2]
                probes[k] = verify(p, api, solve, prefix, actor, "shortest", protocol["mateVisits"])
        records.append(dict(hand=hand, search=queried, mates=probes))
    print(json.dumps(records))


if __name__ == "__main__":
    run(*map(Path, sys.argv[1:]))
