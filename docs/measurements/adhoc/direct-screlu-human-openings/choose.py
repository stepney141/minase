"""Select diverse 20-ply histories before reading any results of the continuations."""

import json
import runpy
import subprocess
import sys
from collections import Counter
from hashlib import sha256
from pathlib import Path


def read(path):
    return json.loads(path.read_bytes())


def digest(line):
    return sha256(" ".join(line).encode()).hexdigest()


def inspect(dest, terms, lines):
    data = "".join(json.dumps(dict(moves=m, rules=terms["rules"])) + "\n" for m in lines)
    result = subprocess.check_output([dest / "target/release/start"], input=data, text=True)
    rows = []
    for line, t in zip(lines, map(json.loads, result.splitlines()), strict=True):
        assert t["side"] == len(line) % 2 and t["position"].endswith(" " + "bw"[t["side"]])
        assert t["win"] is None or t["win"][1] in (1, 3)
        rows.append(dict(moves=line, **t))
    return rows


def describe(entries):
    wins = [[i, *r["win"]] for i, r in enumerate(entries, 1) if r["win"] is not None]
    return dict(
        n=len(entries),
        boards=len({r["position"] for r in entries}),
        forced=wins,
        lengths=Counter(len(r["moves"]) for r in entries),
    )


def randomized(dest, spec, label):
    source = Path("data/matches", label)
    m = read(source / "manifest.json")
    assert ",".join(m["canonical_rules"]) == spec["rules"]
    lines = []
    points = []
    for i in range(1, 201):
        pair = read(source / "pairs" / f"{i:020}.json")
        assert pair["pair_number"] == i and pair["category"] in range(5)
        assert {g["candidate_color"] for g in pair["games"]} == {"black", "white"}
        lines.append(pair["opening"]["moves"])
        points.append(pair["category"] / 4)
    rows = inspect(dest, spec, lines)
    keep = [v for v, r in zip(points, rows, strict=True) if r["win"] is None]
    return dict(
        **describe(rows),
        score=sum(points) / len(points),
        remaining=len(keep),
        score_without=sum(keep) / len(keep),
    )


def choose(dest, source):
    spec = read(Path(__file__).with_name("design.json"))
    path = Path("data/lishogi/games.ndjson")
    assert sha256(path.read_bytes()).hexdigest() == spec["source"]
    candidates = runpy.run_path(str(source))["cases"]
    lines = [
        tuple(r["moves"].split()[: spec["plies"]])
        for r in candidates(path)
        if r["stage"] == 40 and min(r["rating"], r["opponent"]) >= spec["minimum"]
    ]
    assert len(lines) == 669 and all(len(line) == 20 for line in lines)
    unique = sorted(set(lines), key=digest)
    assert len({digest(m) for m in unique}) == len(unique) == 658
    examined = inspect(dest, spec, unique)
    seen = set()
    boards = set()
    selected = []
    for r in examined:
        prefix = r["moves"][: spec["group"]]
        if prefix in seen or r["position"] in boards:
            continue
        seen.add(prefix)
        boards.add(r["position"])
        selected.append(r)
        if len(selected) == spec["pairs"]:
            break
    assert len(selected) == spec["pairs"]
    initial = inspect(dest, spec, [[]])
    assert initial[0]["win"] is None
    payload = json.dumps(initial + selected, separators=(",", ":")).encode()
    out = dest / "starts.json"
    out.write_bytes(payload)
    regular = {
        k: randomized(dest, spec, spec["reference"].removesuffix("stc") + k) for k in ("stc", "ltc")
    }
    print(
        json.dumps(
            dict(
                sha256=sha256(payload).hexdigest(),
                source=len(lines),
                unique=len(unique),
                groups=len({m[: spec["group"]] for m in unique}),
                human=describe(selected),
                standard=regular,
            ),
            allow_nan=False,
        )
    )


if __name__ == "__main__":
    choose(*map(Path, sys.argv[1:]))
