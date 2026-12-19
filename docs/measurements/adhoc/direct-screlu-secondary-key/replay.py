"""Check the diagonal searches and measure changes off the diagonal at 20k."""

import json
import os
import runpy
import subprocess
import sys
import tempfile
from collections import Counter
from hashlib import sha256
from pathlib import Path


def digest(data):
    return sha256(json.dumps(data, sort_keys=True).encode()).hexdigest()


def searches(api, exe, net, inputs, mode=None):
    env = os.environ.copy()
    if mode is not None:
        assert mode in ("uc", "uu", "cc", "cu")
        env["QR_MODE"] = mode
    with (
        tempfile.TemporaryFile() as err,
        subprocess.Popen(
            [exe, "--protocol", "usi"],
            stdin=subprocess.PIPE,
            stdout=subprocess.PIPE,
            text=True,
            stderr=err,
            env=env,
        ) as proc,
    ):
        try:
            api["setup"](proc, net, 99999)
            out = [api["query"](proc, hist, "nodes 20000") for hist, _ in inputs]
        finally:
            if proc.poll() is None:
                api["send"](proc, "quit")
            if proc.wait(timeout=45):
                err.seek(0)
                raise ValueError(err.read(1500))
        for (hist, _), res in zip(inputs, out, strict=True):
            assert res["state"].startswith("state rules L1,L2,P0,P3,R1,E1,E3 board ")
            assert 0 < res["depths"][-1][3] <= 20000
            assert (" b " if len(hist) % 2 == 0 else " w ") in res["state"]
        err.seek(0)
        stats = Counter()
        for row in err:
            assert mode is not None and row.startswith(b"QR "), row[:120]
            n, pairs, tied, reverse, changed, head = map(int, row.split()[1:])
            assert n >= 0 and pairs == n * (n - 1) // 2 and 0 <= reverse <= changed <= tied <= pairs
            assert 0 <= head <= min(1, changed)
            stats.update(
                tables=1,
                choices=int(n > 1),
                tied=int(tied > 0),
                reversed=int(reverse > 0),
                reordered=int(changed > 0),
                first=head,
                pairs=pairs,
                primary_ties=tied,
                strict=reverse,
                full=changed,
            )
        assert bool(stats) == (mode is not None)
    return out, stats


def trace(game, opening):
    hist = list(opening)
    rows = []
    for turn in game["turns"]:
        assert turn["side"] == ("black", "white")[len(hist) % 2]
        move = turn["response"]["usi"]
        if turn["side"] == game["candidate_color"]:
            rows.append((hist.copy(), turn))
        hist.append(move)
    return rows


def samples(path, mode):
    for i in range(1, 9 if mode == "fresh" else 2):
        pair = json.loads((path / "pairs" / f"{i:020d}.json").read_bytes())
        assert pair["pair_number"] == i and len(pair["games"]) == 2
        assert [g["candidate_color"] for g in pair["games"]] == ["black", "white"]
        for j, game in enumerate(pair["games"], 1):
            rows = trace(game, pair["opening"]["moves"])
            assert len(rows) > 10
            if mode == "fresh":
                for k in (0, len(rows) // 2, len(rows) - 5):
                    yield [i, j, k + 1], [rows[k]]
            else:
                yield [i, j, 1], rows


def compare(api, folder, net, origin, swapped, baseline, mode):
    counts = Counter()
    stats = Counter()
    inputs_hashes = []
    outcomes = []
    for key, inputs in samples(folder, mode):
        inputs_hashes.append(digest(inputs))
        base, _ = searches(api, baseline, net, inputs)
        same, _ = searches(api, origin, net, inputs)
        assert base == same, (folder.name, mode, key)
        alternate, _ = searches(api, swapped, net, inputs)
        if mode == "fresh":
            for fixed, expected in ((origin, base), (swapped, alternate)):
                assignment = origin.name[-1] + fixed.name[-1]
                mirror, probe = searches(api, origin.parent / "probe", net, inputs, assignment)
                assert mirror == expected, (key, assignment, "probe mismatch")
                if fixed == origin:
                    stats.update(probe)
        outcomes.append([key, digest(base), digest(alternate)])
        for (prefix, t), a, b in zip(inputs, base, alternate, strict=True):
            assert a["state"] == b["state"]
            da, db = a["depths"][-1], b["depths"][-1]
            if mode == "retained":
                old = t["evaluation"]
                assert old["perspective"] == t["side"] and old["bound"] == "exact"
                assert a["best"] == t["response"]["usi"], (
                    key,
                    len(prefix),
                    a["best"],
                    t["response"],
                )
                if da[1] == "cp":
                    score = {"kind": "cp", "value": int(da[2])}
                else:
                    assert da[1] == "mate"
                    score = {
                        "kind": "mated_in" if da[2].startswith("-") else "mate_in",
                        "moves": abs(int(da[2])),
                    }
                assert da[0] == old["depth"] and score == old["score"], (key, len(prefix), da, old)
            changed = a["depths"] != b["depths"]
            assert changed == (a != b)
            counts.update(
                positions=1,
                changed=int(changed),
                move=int(a["best"] != b["best"]),
                score=int(da[1:3] != db[1:3]),
                depth=int(da[0] != db[0]),
                pv=int(da[4] != db[4]),
                nodes=int(da[3] != db[3]),
                iterations=len(a["depths"]),
            )
    print(
        json.dumps(
            {
                "source": folder.name,
                "mode": mode,
                "inputs": digest(inputs_hashes),
                "totals": counts,
                "probe": stats,
                "searches": outcomes,
            }
        ),
        flush=True,
    )


def main(d, archive, root, baseline, mode):
    assert __debug__ and mode in ("retained", "fresh")
    api = runpy.run_path(str(root / "replay.py"))
    spec = json.loads((d / "policy.json").read_bytes())
    assert sha256(baseline.read_bytes()).hexdigest() == spec["binary"]
    for label, other, tag in [("c", "u", "gc3"), ("u", "c", "rug")]:
        net = archive / (spec["converted_sha256"][label] + ".bin")
        folder = Path("data/matches") / spec["folders"][tag]
        compare(api, folder, net, d / ("order-" + label), d / ("order-" + other), baseline, mode)


if __name__ == "__main__":
    main(*map(Path, sys.argv[1:5]), sys.argv[5])
