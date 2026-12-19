"""Check the integer changes with the actual game executable on a frozen sample."""

import json
import runpy
import sys
from collections import defaultdict
from hashlib import sha256
from pathlib import Path
from statistics import mean

build = runpy.run_path(str(Path(__file__).with_name("build.py")))
truncate = runpy.run_path(str(Path(__file__).with_name("range.py")))["truncate"]


def read(path, digest):
    raw = path.read_bytes()
    assert sha256(raw).hexdigest() == digest, path
    return raw


def rounded(n, d):
    q, r = divmod(n, d)
    return q + int(2 * r > d or (2 * r == d and q % 2 == 1))


def compare_arrays(key, old, new, stages, shift, scale):
    if key == "u":
        return [
            tuple(w + r for w, r in zip(stages, step, strict=True))
            for step in ([0] * len(stages), [v for v in shift for _ in range(2)])
        ]
    data = [build["psqt_section"](b, scale) for b in (old, new)]
    (start, stop, a), (start2, stop2, b) = data
    assert start == start2 and stop == stop2
    assert old[:start] == new[:start] and old[stop:] == new[stop:]
    assert [v - u for u, v in zip(a, b, strict=True)] == shift
    return a, b


def linear(data, weight, scale):
    own, other = data["indices"]
    if scale == 8:
        q = data["pieces"] - 2
        n = sum(q * weight[2 * i] + (90 - q) * weight[2 * i + 1] for i in own)
        return truncate(n, 720)
    n = sum(weight[i] for i in own) - sum(weight[i] for i in other)
    return truncate(n, 2)


def score(
    engine, api, evaluate, program, folder, digest, key, positions, indices, w, scale
):
    rules = "L1,L3,P0,P5,P6,R2,E1,E2"
    network = folder / (digest + ".bin")
    cfg = ({"net": digest}, program, str(network))
    result = defaultdict(list)
    with engine(api, cfg, rules) as player:
        for i, (pos, row) in enumerate(zip(positions, indices, strict=True)):
            moves = pos["moves"]
            view = dict(moves=moves, side=len(moves) % 2, rules=rules)
            state, values = evaluate(api, player, view, key)
            if key != "u":
                assert values["fv-scale"] == scale
            field = "linear" if key == "u" else "psqt"
            expected = linear(row, w, scale)
            assert values[field] == expected, (key, i, values, expected)
            for k, v in values.items():
                result[k].append(v)
            result["state"].append(sha256(state.encode()).hexdigest())
    return dict(result)


def main(folder, archive, positions, refs, out, app, choose, usi):
    design = json.loads((folder / "policy.json").read_bytes())
    read(archive / "combined.json", design["archive"])
    read(archive / "weights.json", design["references"])
    read(folder / "range.jsonl", design["range"])
    read(folder / "slopes.txt", design["slopes"])
    files = json.loads((out / "networks.json").read_bytes())
    assert design["doses"] == build["DOSES"] and files.keys() == design["doses"].keys()
    oldref = json.loads(
        read(
            refs / "base.json",
            "17c194b8431b3c7b9467080f77cb885d7179f57314f15720dc209ff738dbbfa6",
        )
    )
    newref = json.loads(
        read(
            refs / "corrected.json",
            "71563244d738622439746c7af0b24800abb732055ad3eabab787f3484828f9fb",
        )
    )
    gen3 = json.loads(
        read(
            refs / "gen3.json",
            "93899bbdcc2dcf8ddc16885872aab4df710d395986f9c4b5a9143db5a6e128bc",
        )
    )
    raw = read(
        positions / "comparison.jsonl",
        "6d786b1d74d3c7438bf13add327391c34cb7dc4fecc32a8cb401fe2c2224f7e1",
    )
    data = [json.loads(line) for line in raw.splitlines()]
    app = runpy.run_path(str(app / "score.py"))
    rows, _ = app["read"]()
    assert len(rows) == len(data) == 12127
    command = app["command"]
    assert command.parent.name == design["commit"]
    read(command, "7c96519496e3dcb0e87c269a28eed76d7557aac361a9f237085c9eae6373f24d")
    measure = runpy.run_path(str(archive / "static-adjustment/measure.py"))["evaluate"]
    engine = runpy.run_path(str(choose))["engine"]
    api = runpy.run_path(str(usi))
    _, stages, delta = build["delta"](positions)
    reference_states = None
    for name, (key, num, den) in design["doses"].items():
        assert [files[name][k] for k in ("source", "num", "den")] == [key, num, den]
        scale = {"u": 8, "g": 11, "j": 12}[key]
        shift = [rounded(x * scale * num, 8 * den) for x in delta]
        assert sum(bool(n) for n in shift) == 6016
        sources = [(archive, build["SOURCE"][key]), (out, files[name]["sha256"])]
        old, new = [read(d / (digest + ".bin"), digest) for d, digest in sources]
        weights = compare_arrays(key, old, new, stages, shift, scale)
        pair = []
        for (root, digest), w in zip(sources, weights, strict=True):
            obs = score(
                engine, api, measure, command, root, digest, key, rows, data, w, scale
            )
            states = obs.pop("state")
            if reference_states is None:
                reference_states = states
            assert states == reference_states
            pair.append(obs)
        base, test = pair
        if key == "u":
            assert (
                base == oldref
                and newref["nonlinear"] == base["nonlinear"] == test["nonlinear"]
            )
        else:
            assert base["dense"] == test["dense"]
            if key == "g":
                assert base["evaluation"] == gen3["evaluation"]
        effect = [
            b - a for a, b in zip(base["evaluation"], test["evaluation"], strict=True)
        ]
        for lo, hi in [(2, 92), (81, 92), (61, 80), (41, 60), (2, 40)]:
            ids = [i for i, d in enumerate(data) if lo <= d["pieces"] <= hi]
            err = []
            for i in ids:
                own, them = data[i]["indices"]
                total = sum(shift[k] for k in own)
                assert total == -sum(shift[k] for k in them)
                assert abs(effect[i] - total / scale) < 2 + 1 / scale
                observed = newref["evaluation"][i] - oldref["evaluation"][i]
                err.append(abs(observed - effect[i]))
            print(
                json.dumps(
                    dict(
                        label=name,
                        low=lo,
                        high=hi,
                        n=len(ids),
                        mean_abs_effect=mean(abs(effect[i]) for i in ids),
                        error_to_c_u=mean(err),
                        min_effect=min(effect[i] for i in ids),
                        max_effect=max(effect[i] for i in ids),
                        changed=sum(effect[i] != 0 for i in ids),
                    )
                ),
                flush=True,
            )


if __name__ == "__main__":
    assert __debug__
    main(*map(Path, sys.argv[1:]))
