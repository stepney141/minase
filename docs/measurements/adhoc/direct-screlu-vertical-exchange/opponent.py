"""Change only the opponent and measure the change in the paired score difference."""

import json
import runpy
import sys
from contextlib import ExitStack
from hashlib import sha256
from pathlib import Path

import numpy as np


def original(names):
    versions = [
        json.loads(Path("data/matches", name, "manifest.json").read_bytes())["baseline"]
        for name in names
    ]
    first = versions[0]
    assert all(
        first[key] == spec[key]
        for spec in versions
        for key in ("identity", "options", "network_sha256")
    )
    info = first["identity"]
    assert info["hash"] == "6ba7768bb61be2efd4833bc8707cde1baa047abe" and not info["args"]
    path = Path("target/match-cache", info["hash"], "minase")
    assert sha256(path.read_bytes()).hexdigest() == info["sha256"]
    ((option, net),) = first["options"]
    assert (
        option == "EvalFile"
        and sha256(Path(net).read_bytes()).hexdigest() == first["network_sha256"]
    )
    return {"net": first["network_sha256"]}, path, net


def play(folder, tools, module, cases, choose, owner):
    opponent = original(owner[0]["source"])
    assert opponent[1] != owner[1] and opponent[2] != owner[2]
    api = runpy.run_path(str(module))
    continuation = runpy.run_path(str(tools / "continue.py"))["play"]
    dest = folder / "original"
    dest.mkdir(exist_ok=True)
    for i, r in enumerate(cases):
        settings = {"black": opponent, "white": opponent}
        settings[r["side"]] = owner
        assert ["black", "white"][len(r["moves"]) % 2] == r["side"]
        for key in ("actual", "safe") if i % 2 == 0 else ("safe", "actual"):
            out = dest / f"{i:04d}-{key}.json"
            if out.is_file():
                previous = json.loads(out.read_bytes())
                assert previous["key"] == r["key"] and previous["moves"][0] == r[key]
                assert (
                    previous["label"] == key
                    and previous["nodes"] == 20000
                    and previous["opponent"] == opponent[0]["net"]
                )
                continue
            with ExitStack() as stack:
                engines = [
                    stack.enter_context(choose["engine"](api, settings[s], r["rules"]))
                    for s in ("black", "white")
                ]
                result = continuation(api, engines, r["moves"], [r[key]], 20000, r["rules"])
            entry = dict(
                key=r["key"], label=key, nodes=20000, opponent=opponent[0]["net"], **result
            )
            with out.open("x") as f:
                json.dump(entry, f, separators=(",", ":"))
        print(i, flush=True)


def report(folder, tools, notation, checker, cases):
    paired = runpy.run_path(str(folder / "paired.py"))
    detail = runpy.run_path(str(folder / "report.py"))["details"]
    api = runpy.run_path(str(notation))
    pieces = runpy.run_path(str(checker))
    groups = {}
    results = {"original": [], "20000": []}
    lines = []
    matrix = np.zeros((2, 2), int)
    for i, r in enumerate(cases):
        group = groups.setdefault(tuple(r["cluster"]), [])
        row = []
        for source in results:
            item = {"cluster": r["cluster"]}
            for k in ("safe", "actual"):
                value, line = paired["load"](folder / source, i, r, k, r["side"], 20000)
                assert value["moves"][0] == r[k]
                item[k] = value
                lines.append(line)
            taken, vertical = detail(r, item["actual"]["moves"], api, pieces)
            other, _ = detail(r, item["safe"]["moves"], api, pieces)
            assert not other
            row.extend(
                [
                    item["safe"]["score"] - item["actual"]["score"],
                    int(taken and vertical),
                    int(item["actual"]["moves"][1] == r["capture"]),
                ]
            )
            results[source].append(item)
        matrix[row[1], row[4]] += 1
        group.append((*row, 1))
    paired["verify"](lines, tools / "target/release/referee")
    scores = {s: paired["pairs"](v, "safe", "actual") for s, v in results.items()}
    assert scores["20000"] == json.loads((folder / "report-20000.json").read_bytes())["all"]
    raw = np.stack([np.asarray(g).sum(axis=0) for g in groups.values()])
    size = len(raw)
    sel = np.vstack(
        [np.ones(size), np.random.default_rng(1).multinomial(size, [1 / size] * size, 10000)]
    )
    sums = sel @ raw
    deltas = (sums[:, :3] - sums[:, 3:6]) / sums[:, 6, None]
    d = scores["original"]["diff"] - scores["20000"]["diff"]
    assert np.isclose(d, deltas[0, 0]) and matrix.sum() == len(cases)
    print(
        json.dumps(
            dict(
                scores=scores,
                observed=sums[0].tolist(),
                matrix=matrix.tolist(),
                change=deltas[0].tolist(),
                interval=np.quantile(deltas[1:], [0.025, 0.975], axis=0).T.tolist(),
            )
        )
    )


if __name__ == "__main__":
    base, src, tools = map(Path, sys.argv[2:5])
    choose = runpy.run_path(str(base / "choose.py"))
    owner, rows = runpy.run_path(str(base / "play.py"))["read"](base, src, choose)
    if sys.argv[1] == "play":
        play(base, tools, Path(sys.argv[5]), rows, choose, owner)
    elif sys.argv[1] == "report":
        report(base, tools, Path(sys.argv[5]), Path(sys.argv[6]), rows)
    else:
        raise ValueError(sys.argv[1])
