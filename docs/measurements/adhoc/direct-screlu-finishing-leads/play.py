"""Compare conversions of first material leads from identical histories."""

import json
import runpy
import sys
from contextlib import ExitStack
from hashlib import sha256
from pathlib import Path


def records(design, source, role):
    assert sha256((source / "series.jsonl").read_bytes()).hexdigest() == design["summary"]
    cases = []
    clusters = {}
    for n in design["source"]:
        data = source / (n + ".checked.jsonl")
        meta = json.loads(Path("data/matches", n, "manifest.json").read_bytes())
        for r in map(json.loads, data.read_bytes().splitlines()):
            name, num, _, chosen, limit = r["key"]
            assert n == name and r["rules"] == ",".join(meta["canonical_rules"])
            assert r["cluster"][1] == num
            assert clusters.setdefault((meta["seed"], num), r["cluster"]) == r["cluster"]
            if chosen == role and limit == design["threshold"]:
                cases.append(r)
    assert len({tuple(r["key"]) for r in cases}) == len(cases) == [775, 391][role]
    assert len({tuple(r) for r in clusters.values()}) == len(clusters)
    return cases


def settings(run):
    return json.loads(Path("data/matches", run, "manifest.json").read_bytes())


def config(design):
    base = settings(design["source"][0])
    for run in design["source"]:
        info = settings(run)
        for k in ("candidate", "baseline"):
            for f in ("identity", "options", "network_sha256"):
                assert base[k][f] == info[k][f]
    gen = settings("direct-screlu-evaluation-placement-corrected")

    def variant(src, net):
        identity = src["identity"]
        assert identity["args"] == []
        binary = Path("target/match-cache", identity["hash"], "minase")
        assert sha256(binary.read_bytes()).hexdigest() == identity["sha256"]
        ((opt, network),) = net["options"]
        assert (
            opt == "EvalFile"
            and sha256(Path(network).read_bytes()).hexdigest() == net["network_sha256"]
        )
        return ({"net": net["network_sha256"]}, binary, network)

    public = base["baseline"]
    both = base["candidate"]
    assert gen["candidate"]["network_sha256"] == both["network_sha256"]
    assert gen["baseline"]["network_sha256"] == public["network_sha256"]
    return dict(
        release=variant(public, public),
        weights=variant(gen["candidate"], both),
        coefficients=variant(both, public),
        both=variant(both, both),
    )


def labels(design, role, limit):
    assert role in (0, 1) and limit in design["limits"]
    assert limit == 20000 or role == 1
    return design["challengers"] if role == 1 and limit == 20000 else design["reduced"]


def run(folder, source, api_path, tools, trade, role, limit, low, high):
    spec = json.loads((folder / "design.json").read_bytes())
    cases = records(spec, source, role)
    assert 0 <= low < high <= len(cases)
    settings = config(spec)
    keys = labels(spec, role, limit)
    api = runpy.run_path(str(api_path))
    engine = runpy.run_path(str(trade / "choose.py"))["engine"]
    play = runpy.run_path(str(tools / "continue.py"))["play"]
    dest = folder / f"{role}-{limit}"
    dest.mkdir(exist_ok=True)
    for i in range(low, high):
        r = cases[i]
        j = i % len(keys)
        for label in keys[j:] + keys[:j]:
            output = dest / f"{i:04d}-{label}.json"
            if output.is_file():
                prior = json.loads(output.read_bytes())
                assert (
                    prior["key"] == r["key"] and prior["label"] == label and prior["nodes"] == limit
                )
                continue
            with ExitStack() as stack:
                players = [
                    stack.enter_context(
                        engine(
                            api,
                            settings[label if side == r["side"] else spec["opponent"]],
                            r["rules"],
                        )
                    )
                    for side in (0, 1)
                ]
                result = play(api, players, r["moves"], [], limit, r["rules"])
            with output.open("x") as f:
                json.dump(
                    dict(key=r["key"], nodes=limit, label=label, **result), f, separators=(",", ":")
                )
        print(i, flush=True)


if __name__ == "__main__":
    run(*map(Path, sys.argv[1:6]), *map(int, sys.argv[6:]))
