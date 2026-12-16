"""Play or check matched continuations at the first recorded material lead."""

import json
import runpy
import sys
from contextlib import ExitStack
from hashlib import sha256
from pathlib import Path
from statistics import median


def verified(path, digest):
    raw = path.read_bytes()
    assert sha256(raw).hexdigest() == digest, path
    return raw


def inputs(d, study, previous, group):
    protocol = json.loads((d / "study.json").read_bytes())
    assert [protocol[k] for k in ("threads", "hash_mib", "nodes", "ply_limit")] == [
        1,
        32,
        20000,
        4096,
    ]
    sha = protocol["sha256"]
    root = d.parent
    plan = json.loads(verified(root / "policy.json", sha["recipe"]))
    source = json.loads(verified(previous / "design.json", sha["source"]))
    shared = runpy.run_path(str(previous / "play.py"))
    job = protocol["sets"][group]
    if job["input"] == "gc3":
        data = root / "gc3" / (plan["folders"]["gc3"] + ".checked.jsonl")
        hits = map(json.loads, verified(data, sha["leads"]).splitlines())
        cases = [x for x in hits if x["key"][3:] == [job["choice"], job["threshold"]]]
    else:
        assert group == "old30" and job["input"] == "v350"
        assert source["threshold"] == job["threshold"] and source["opponent"] == job["against"]
        cases = shared["records"](source, study / "leads", job["choice"])
    assert len(cases) == job["count"] == len({tuple(x["key"]) for x in cases})
    assert all(len(x["moves"]) % 2 == x["side"] and x["lead"] >= job["threshold"] for x in cases)
    return protocol, plan, shared, source, cases


def choices(plan, shared, source, root):
    old = shared["config"](source)
    base = shared["settings"](plan["folders"]["gc3"])
    entry = base["candidate"]["identity"]
    assert entry["hash"] == plan["commit"] and not entry["args"]
    binary = Path("target/match-cache", entry["hash"], "minase")
    verified(binary, entry["sha256"])
    configs = {"both": old["both"]}
    for label in ("g", "j", "c", "v"):
        net = plan["converted_sha256"][label]
        path = root / (net + ".bin")
        verified(path, net)
        configs[label] = ({"net": net}, binary, str(path))
    assert old["weights"][:2] == configs["c"][:2]
    assert old["both"][0] == configs["c"][0]
    return configs


def continue_play(api, tools, trade, folder, cases, job, configs, label, start, end, limit):
    engine = runpy.run_path(str(trade / "choose.py"))["engine"]
    play = runpy.run_path(str(tools / "continue.py"))["play"]
    assert label in job["labels"] and 0 <= start < end <= len(cases)
    for i in range(start, end):
        output = folder / f"{i:04d}-{label}.json"
        assert not output.exists(), output
        r = cases[i]
        with ExitStack() as stack:
            players = [
                stack.enter_context(
                    engine(api, configs[label if r["side"] == s else job["against"]], r["rules"])
                )
                for s in range(2)
            ]
            result = play(api, players, r["moves"], [], limit, r["rules"])
        with output.open("x") as f:
            json.dump(
                dict(key=r["key"], label=label, nodes=limit, **result), f, separators=(",", ":")
            )
        print(label, i, len(result["moves"]), result["status"], flush=True)


def measure(folder, cases, previous, stats, tools, job, protocol):
    limit = protocol["nodes"]
    assert len(list(folder.glob("*.json"))) == len(cases) * len(job["labels"])
    if "reuse" in job:
        known = json.loads(verified(previous / "items-1-20000.json", protocol["sha256"]["results"]))
        assert len(known) == len(cases)
    items = []
    lines = []
    for i, r in enumerate(cases):
        row = {"cluster": r["cluster"], "key": r["key"]}
        for label in ("g", "j", "c", "v"):
            reused = label not in job["labels"]
            path, name = (previous / "1-20000", job["reuse"]) if reused else (folder, label)
            x, line = stats["load"](path, i, r, name, ("black", "white")[r["side"]], limit)
            lines.append(line)
            assert x.pop("moves")
            if reused:
                assert label == "c" and known[i]["key"] == r["key"] and known[i][name] == x
            row[label] = x
        items.append(row)
        if len(lines) >= 160:
            stats["verify"](lines, tools / "target/release/referee")
            lines = []
    if lines:
        stats["verify"](lines, tools / "target/release/referee")
    out = {a + "-" + b: stats["pairs"](items, a, b) for a, b in ["cg", "jg", "vg", "vj"]}
    out["early_wins"] = {
        a: sum(x[a]["score"] == 1 and x[a]["turns"] <= 100 for x in items) for a in "gcjv"
    }
    out["median_ply"] = median(len(r["moves"]) for r in cases)
    out["median_enemy"] = median(r["enemy"] for r in cases)
    print(json.dumps(out, indent=2, allow_nan=False))


def main(d, study, previous, trade, tools, replay, group, action, args):
    protocol, plan, shared, source, cases = inputs(d, study, previous, group)
    configs = choices(plan, shared, source, d.parent)
    folder = d / group
    job = protocol["sets"][group]
    if action == "check":
        assert not args
        print(group, len(cases), len({tuple(x["cluster"]) for x in cases}))
    elif action == "play":
        label, begin, end = args
        continue_play(
            runpy.run_path(str(replay)),
            tools,
            trade,
            folder,
            cases,
            job,
            configs,
            label,
            int(begin),
            int(end),
            protocol["nodes"],
        )
    elif action == "measure":
        assert not args
        measure(
            folder, cases, previous, runpy.run_path(str(trade / "paired.py")), tools, job, protocol
        )
    else:
        raise ValueError(action)


if __name__ == "__main__":
    main(*map(Path, sys.argv[1:7]), sys.argv[7], sys.argv[8], sys.argv[9:])
