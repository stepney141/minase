"""Read the complete matched opening sets. Stop on the baseline player's turn."""

import json
import runpy
import struct
import subprocess
import sys
from collections import Counter
from hashlib import sha256
from pathlib import Path


def starting_boards():
    starts = Counter()
    files = {}
    plies = Counter()
    for seed in [*range(7100000, 10000000, 100000), 10100000]:
        path = Path(f"data/nnue-lr-schedule-gen/generated-{seed}.bin")
        data = path.read_bytes()
        assert data[:8] == b"MNSD\x02\x00\x00\x00"
        assert data[8:40].rstrip(b"\0") == b"L0,P0,R1,E0"
        assert data[40:80] == b"31c2a465820007fe0136471cc5d239bd7202f8a1"
        assert data[112:120] == bytes(8)
        ident, games, positions = struct.unpack_from("<QQQ", data, 128)
        assert ident == seed and len(data) == 152 + games * 161 + positions * 7
        i = 152
        for _ in range(games):
            ply, count = struct.unpack_from("<HI", data, i + 8)
            assert count
            starts[data[i + 14 : i + 158]] += 1
            plies[ply] += 1
            i += 161 + 7 * count
        assert i == len(data)
        files[seed] = sha256(data).hexdigest()
    return starts, files, plies


def games(d, tag, name):
    base = d.parent / tag
    raw = base / (name + ".checked.jsonl")
    hits = {}
    for row in map(json.loads, raw.read_bytes().splitlines()):
        if row["key"][3:] == [1, 1500]:
            assert row["lead"] >= 1500 and row["key"][0] == name
            key = tuple(row["key"][1:3])
            assert key not in hits
            hits[key] = row
    totals = json.loads((base / "checked.json").read_bytes())["scores"]
    (rules,) = {x["rules"] for x in hits.values()}
    assert rules == "L1,L2,P0,P3,R1,E1,E3"
    colors = ("black", "white")
    for n in range(1, 201):
        pair = json.loads(
            Path("data/matches", name, "pairs", f"{n:020}.json").read_bytes()
        )
        op = pair["opening"]
        opening = op["moves"]
        assert pair["pair_number"] == n and 0 < len(opening) <= 60
        results = []
        for g, side in zip(pair["games"], (1, 0), strict=True):
            assert g["candidate_color"] == colors[1 - side]
            line = opening.copy()
            for t in g["turns"]:
                assert (
                    t["side"] == colors[len(line) % 2] and t["stop_reason"] == "nodes"
                )
                assert t["response"]["kind"] == "move"
                line.append(t["response"]["usi"])
            end = g["termination"]
            if end["kind"] == "adjudicated_draw":
                score = 0.5
            else:
                assert end["kind"] == "adjudicated_win" and end["winner"] in colors
                score = int(end["winner"] == colors[side])
            results.append(score)
            lead = -1
            k = (n, 2 - side)
            if k in hits:
                pos = hits.pop(k)
                lead = len(pos["moves"])
                assert line[:lead] == pos["moves"] and len(opening) <= lead < len(line)
                assert lead % 2 == side == pos["side"] and pos["cluster"] == [
                    op["seed"],
                    n,
                ]
            yield {
                "key": [tag, *k],
                "moves": line,
                "side": side,
                "rules": rules,
                "score": score,
                "opening": len(opening),
                "seed": op["seed"],
                "lead": lead,
            }
        assert pair["category"] == 4 - 2 * sum(results) == totals[n - 1] * 4
    assert not hits


def replay(d, games):
    lines = (
        f"{r['opening']} {r['side']} {r['lead']} " + " ".join(r["moves"]) + "\n"
        for r in games
    )
    data = subprocess.run(
        [d / "stop"],
        input="".join(lines),
        text=True,
        check=True,
        stdout=subprocess.PIPE,
    )
    return map(json.loads, data.stdout.splitlines())


def extra(d, study, previous, trade):
    lead = d.parent / "conversion"
    lib = runpy.run_path(str(lead / "diagnose.py"))
    probes = [
        p
        for p in map(json.loads, (lead / "probes.jsonl").read_bytes().splitlines())
        if p["group"] == "g15"
    ]
    table = lib["assemble"](lead, study, previous, trade, "g15", probes)
    return {tuple(p["key"][1:3]): (p, r) for p, r in zip(probes, table, strict=True)}


def main(d, study, previous, trade, output):
    assert __debug__
    policy = json.loads((d / "study.json").read_bytes())
    config = (d.parent / "combined.json").read_bytes()
    assert sha256(config).hexdigest() == policy["archive"]
    plan = json.loads(config)
    starts, digests, plies = starting_boards()
    opens, overlap, stats = {}, Counter(), {}
    replayed = extra(d, study, previous, trade)
    with output.open("x") as stream:
        for tag, match in policy["cohorts"].items():
            assert "-".join(plan["labels"][tag]).upper() == match
            rows = list(games(d, tag, plan["folders"][tag]))
            assert len(rows) == 400
            total = Counter()
            for r, b in zip(rows, replay(d, rows), strict=True):
                _, n, i = r["key"]
                side, line, op = r["side"], r["moves"], r["opening"]
                assert b["start"][0] == op and ("lead" in b) == (r["lead"] != -1)
                assert (60 + side < len(line)) == ("60" in b)
                assert (120 + side < len(line)) == ("120" in b)
                opening = (r["seed"], line[:op], bytes(b["start"][1]))
                assert opens.setdefault(n, opening) == opening
                total[f"outcome{r['score']}"] += 1
                for label, (ply, fields) in b.items():
                    if label == "start" or tag == "gc3" and label != "lead":
                        continue
                    assert len(fields) == 144 and ply % 2 == side
                    board = bytes(fields)
                    size = len(board) - board.count(0)
                    assert label != "pieces" or size <= 60
                    key = [tag, n, i, label]
                    row = {
                        "key": key,
                        "side": side,
                        "rules": r["rules"],
                        "score": r["score"],
                        "size": size,
                        "moves": line[:ply],
                    }
                    if tag == "gc3":
                        check, outcome = replayed.pop((n, i))
                        assert (
                            outcome["ply"] == ply and outcome["original"] == r["score"]
                        )
                        row["scores"] = {k: outcome["score"][k] for k in "jv"}
                        row["static"] = {k: check[k]["static"] for k in "gcj"}
                    if board in starts:
                        overlap[tag + "-" + label] += 1
                    total[label] += 1
                    if r["score"] == 0.5:
                        total[label + "-draw"] += 1
                    print(json.dumps(row, separators=(",", ":")), file=stream)
            stats[tag] = total
    assert not replayed and len(opens) == 200
    boards = {x[2] for x in opens.values()}
    print(
        json.dumps(
            {
                "prior_sha256": digests,
                "games": starts.total(),
                "unique": len(starts),
                "plies": plies,
                "openings": len(boards),
                "common": len(boards.intersection(starts)),
                "selected": overlap,
                "counts": stats,
            }
        )
    )


if __name__ == "__main__":
    main(*map(Path, sys.argv[1:]))
