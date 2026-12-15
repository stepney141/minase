"""Compare promotion with the legal alternative on the same recorded move."""
from collections import Counter
import json
from pathlib import Path
import sys

import numpy as np


SLIDERS = ("Lance", "ReverseChariot", "SideMover", "VerticalMover", "Bishop",
           "Rook", "DragonHorse", "DragonKing")
CORRECTED = "d7a1edb63e8acab062eb24cc52fb137a610ffc8a94243c7a75f42c89e13f5451"
BEFORE = "d45c5cb256bf20f9aa9c5357154eed5296e88c820f2f96edd00423cfdb505264"


def band(item):
    e = item["evaluation"]
    if not e or e["score"]["kind"] != "cp":
        return "other"
    assert e["perspective"] == item["side"]
    cp = e["score"]["value"]
    return "low" if cp < -300 else "high" if cp > 300 else "middle"


def check(row):
    before = row["stay"]
    after = row["promote"]
    assert before["count"] == after["count"] and before["state"] == row["state"]
    assert before["state"] >= 29 and after["state"] < 29
    assert row["promoted"] == row["move"].endswith("+")
    assert type(row["taken"]) is bool
    for v, w in zip(before["value"], after["value"], strict=True):
        assert max(abs(v), abs(w)) < 28999
    return [w - v for v, w in zip(before["value"], after["value"], strict=True)]


def counts(items):
    rows = np.zeros((3, 2, 2), dtype=np.int64)
    for m in items:
        for j, v in enumerate(m["gain"]):
            rows[0,j] += (1,v < 0)
        for i in ([1] if m["taken"] else [1,2]):
            rows[i,int(m["candidate"])] += (1,not m["promoted"])
    return rows


def contrast(draws, data):
    sums = data.sum(axis=0)
    p = sums[...,1] / sums[...,0]
    resampled = draws @ data.reshape(len(data),-1)
    resampled = resampled.reshape(len(draws), *sums.shape)
    assert (resampled[...,0] > 0).all()
    q = resampled[...,1] / resampled[...,0]
    intervals = np.percentile(q[:,:,1] - q[:,:,0], [2.5,97.5], axis=0)
    return dict(counts=sums.tolist(), rates=p.tolist(),
                delta=(p[:,1]-p[:,0]).tolist(), ci=intervals.T.tolist())


def report(path):
    games = [json.loads(s) for s in path.read_bytes().splitlines()]
    name, = {r["name"] for r in games}
    manifest = json.loads(Path("data/matches", name, "manifest.json").read_bytes())
    a,b = manifest["candidate"], manifest["baseline"]
    assert a["identity"] == b["identity"]
    assert [a["network_sha256"], b["network_sha256"]] == [CORRECTED, BEFORE]
    pairs = sorted({r["pair"] for r in games})
    assert len(pairs) == 199
    assert [(r["pair"],r["game"],r["candidate"]) for r in games] == [
        (i,j,c) for i in pairs for j,c in [(1,"black"),(2,"white")]]
    valid = {i:[] for i in pairs}
    others = []
    exceptions = []
    seen = Counter()
    for game in games:
        for m in game["choices"]:
            assert m["candidate"] == (m["side"] == game["candidate"])
            if "terminal" in m["stay"] or "terminal" in m["promote"]:
                seen["terminal"] += 1
                continue
            m["gain"] = check(m)
            if m["kind"] not in SLIDERS:
                others.append(m)
                continue
            assert m["state"] == 31 + SLIDERS.index(m["kind"])
            valid[game["pair"]].append(m)
            old,new = m["gain"]
            if old >= 0 > new:
                seen["flip"] += 1
                if not m["taken"]:
                    exceptions.append([game["pair"],game["game"],m["hand"],m["kind"],
                                       m["move"],old,new,m["candidate"]])
            if old < 0 <= new:
                seen["reverse"] += 1
    all_moves = sum(valid.values(), [])
    groups = {**{k:[m for m in all_moves if m["kind"]==k] for k in SLIDERS},
              **{k:[m for m in all_moves if band(m)==k] for k in ("low","middle","high","other")},
              **{k:[m for m in all_moves if m["capture"]==v] for k,v in (("take",True),("quiet",False))},
              "other_pieces":others}
    rng = np.random.Generator(np.random.PCG64(1))
    draw = rng.multinomial(len(pairs), np.full(len(pairs), 1/len(pairs)), size=10000)
    stat = contrast(draw,np.stack([counts(v) for v in valid.values()]))
    assert stat["counts"] == counts(all_moves).tolist()
    return dict(name=name, games=len(games), pairs=len(pairs), turns=sum(g["turns"] for g in games),
                seen=seen, exceptions=exceptions, main=stat,
                groups={k:counts(v).tolist() for k,v in groups.items()})


if __name__ == "__main__":
    for item in sys.argv[1:]:
        print(json.dumps(report(Path(item)), allow_nan=False))
