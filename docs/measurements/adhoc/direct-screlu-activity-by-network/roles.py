"""Check the opening order, then summarize both players' piece use in each game."""

import json
import runpy
import sys
from pathlib import Path

import numpy as np


def read(path):
    return json.loads(path.read_bytes())


def audit(spec, concurrency):
    data = read(Path("data/matches", spec["name"], "manifest.json"))
    assert data["seed"] == 6813016000000 and data["rules_source"] == "lishogi"
    assert (
        data["concurrency"] == concurrency
        and not data["ponder"]
        and data["mode"] == {"kind": "elo"}
    )
    for side, program, net in zip(
        ["candidate", "baseline"], spec["programs"], spec["weights"], strict=True
    ):
        record = data[side]
        assert data["hash_mb"][side] == 256 and data["engine_threads"][side] == 1
        assert record["identity"]["hash"] == program and record["network_sha256"] == net
        assert record["limit"] == {
            "kind": "time",
            "base_ms": 10000,
            "increment_ms": 100,
            "byoyomi_ms": 0,
        }


def profile(spec, tools, mob, api, concurrency):
    audit(spec, concurrency)
    name = spec["name"]
    unit = {
        tag: runpy.run_path(str(tools / (tag + ".py")))
        for tag in ("impact", "events", "kirin", "mobility", "departures")
    }
    raw = unit["departures"]["games"]
    start = api["parse_board"](api["START"])
    ev = unit["events"]
    counts, keys = ev["sample"](api, mob, name, start, raw)
    assert len(keys) == len(counts) == 400
    reference = read(mob / (name + "=" + name + ".impact.json"))
    reported = read(mob / (name + ".events.json"))
    kinds = {"rook": "r", "bishop": "b", "kirin": "o", "horse": "h"}
    rows = [json.loads(s) for s in (mob / (name + ".jsonl")).open()]
    rays = [json.loads(s) for s in (mob / (name + ".rays.jsonl")).open()]
    games = list(raw(api, name))
    roles = []
    for second in (0, 1):
        assert ev["table"](counts[:, second].sum(axis=0)) == reported[second]
        items = []
        for i, ((line, owner), row, t) in enumerate(zip(games, rows, rays, strict=True)):
            assert row["pair"] == i // 2 + 1 and owner == i % 2 == row["game"] - 1
            assert row["candidate"] == ("black" if owner == 0 else "white")
            assert line[: len(row["opening"]["moves"])] == row["opening"]["moves"]
            flags, _, _ = unit["impact"]["indicators"](row, t, bool(second))
            entry = {
                k + "_" + suffix: flags[j * 3 + f]
                for j, k in enumerate(("either", "rook", "bishop", "kirin"))
                for f, suffix in ((0, "blocked"), (2, "inactive"))
            }
            region = unit["kirin"]["game"](api, unit["mobility"]["RAYS"], line, owner ^ second)[0]
            entry["back"] = int(region == "back")
            for k, piece in kinds.items():
                for event in ("moved", "took", "lost_before_moving"):
                    value = counts[
                        i, second, 1, ev["KINDS"].index(piece), ev["FIELDS"].index(event)
                    ]
                    entry[k + "_" + event] = int(value > 0)
            items.append(entry)
        result = {k: np.array([m[k] for m in items], dtype=int).reshape(200, 2) for k in items[0]}
        for k, v in result.items():
            if k.endswith(("_blocked", "_inactive")):
                assert abs(v.mean() - reference["ab"[second]][k][0]) < 1e-10
        if second == 0:
            kirin = read(mob / (name + ".kirin.json"))
            assert result["back"].sum() == kirin["groups"]["back"]["n"]
        roles.append(result)
    return keys, roles


def compare(a, b, w):
    assert a.keys() == b.keys()
    out = {}
    for k in a:
        left, right = a[k], b[k]
        d = left - right
        vals = w @ d.sum(axis=1) / d.size
        result = dict(
            counts=[int(m.sum()) for m in (left, right)],
            discordant=[int((d == s).sum()) for s in (1, -1)],
            difference=float(d.mean()),
            interval=np.quantile(vals, [0.025, 0.975]).tolist(),
        )
        assert (
            result["counts"][0] - result["counts"][1]
            == result["discordant"][0] - result["discordant"][1]
        )
        out[k] = result
    return out


def run(tools, mob, module):
    spec = read(Path(__file__).with_name("protocol.json"))
    api = runpy.run_path(str(module))
    concurrency = {"d24": 10, "d27": 7, "d28": 7, "d29": 7, "d34": 7}
    assert spec["source"].keys() == concurrency.keys()
    sample = {k: profile(v, tools, mob, api, concurrency[k]) for k, v in spec["source"].items()}
    keys = sample["d24"][0]
    assert all(k == keys for k, _ in sample.values())
    assert len({tuple(k["moves"]) for k, _ in keys}) == 200
    w = np.random.default_rng(1).multinomial(200, [1 / 200] * 200, 10000)
    stats = {
        a + "-" + b: compare(sample[a][1][side], sample[b][1][side], w)
        for a, b, side in spec["contrasts"]
    }
    print(json.dumps(stats, allow_nan=False))


if __name__ == "__main__":
    run(*map(Path, sys.argv[1:]))
