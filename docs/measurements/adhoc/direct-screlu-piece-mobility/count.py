"""Compute one record per opening and player, separately for each game."""

import json
import sys
from collections import Counter
from itertools import groupby
from pathlib import Path

KINDS = "rbhdqo"


def longest(values):
    return max((sum(1 for _ in group) for m, group in groupby(values) if m == 0), default=0)


def summary(pieces):
    result = {}
    for k in KINDS:
        group = [p for p in pieces.values() if p["kind"] == k]
        assert len(group) == (2 if k in "rbhd" else 1)
        a = [p["destinations"][:40] for p in group]
        b = [p["destinations"][40:] for p in group]
        result[k] = {
            "longest": max(longest(v) for v in a),
            "late": max(longest(v) for v in b),
            "through": max(longest(p["destinations"]) for p in group),
            "positions": sum(len(v) for v in a),
            "blocked": sum(v.count(0) for v in a),
            "total": sum(sum(v) for v in a),
            "away": sum(p["away"] for p in group),
            "original": sum(p["original"] for p in group),
            "taken100": sum(p["taken"] is not None and p["taken"] <= 100 for p in group),
            "promoted100": sum(p["promoted"] is not None and p["promoted"] <= 100 for p in group),
            "moved100": sum(p["moved"] is not None and p["moved"] <= 100 for p in group),
            "moved160": sum(p["moved"] is not None for p in group),
        }
    return result


def recount(rows, role):
    games = [(g, summary(g[role])) for g in rows]
    total = {}
    for k in KINDS:
        attrs = [items[k] for _, items in games]
        v = {
            f: sum(a[f] for a in attrs)
            for f in (
                "positions",
                "blocked",
                "total",
                "away",
                "original",
                "taken100",
                "promoted100",
                "moved100",
                "moved160",
            )
        }
        for limit in (10, 20, 30, 40):
            v[str(limit)] = sum(a["longest"] >= limit for a in attrs)
        v["full"] = sum(g["plies"] >= 100 and p[k]["longest"] >= 20 for g, p in games)
        v["next"] = sum(a["late"] >= 20 for a in attrs)
        v["continued"] = sum(a["through"] >= 40 for a in attrs)
        total[k] = v
    both = Counter()
    wdl = {}
    for g, s in games:
        a = s["r"]["longest"] >= 20
        b = s["b"]["longest"] >= 20
        flag = "both" if a and b else "r" if a else "b" if b else "none"
        both[flag] += 1
        if "outcome" not in g or g["plies"] < 100 or not g["valid"]:
            continue
        end = g["outcome"]
        if end["kind"] == "adjudicated_draw":
            index = 1
        else:
            assert end["kind"] == "adjudicated_win"
            index = 2 * int((end["winner"] == g["candidate"]) == (role == "first"))
        for category in (
            flag,
            "any" if a or b else "neither",
            "rook" if a else "openrook",
            "bishop" if b else "openbishop",
        ):
            wdl.setdefault(category, [0, 0, 0])[index] += 1
    return dict(all=total, status=both, ldw=wdl)


def scan(folder, name):
    rows = [json.loads(line) for line in (folder / (name + ".jsonl")).read_bytes().splitlines()]
    human = name == "human2000"
    if human:
        assert len(rows) == 3493 and len({(x["game"], x["player"]) for x in rows}) == len(rows)
    else:
        u = json.loads(Path("data/matches", name, "invocations.json").read_bytes())
        assert {r["target_pairs"] * 2 for r in u} == {len(rows)}
        assert all((g["pair"], g["game"]) == (i // 2 + 1, i % 2 + 1) for i, g in enumerate(rows))
    out = dict(name=name, n=len(rows), full=sum(g["plies"] >= 100 for g in rows))
    for role in ("first",) if human else ("first", "second"):
        out[role] = recount(rows, role)
    return out


if __name__ == "__main__":
    d = Path(sys.argv[1])
    for name in sys.argv[2:]:
        out = scan(d, name)
        with (d / (name + ".json")).open("x") as f:
            json.dump(out, f, allow_nan=False, indent=2)
        print(name, out["n"], out["first"]["status"], flush=True)
