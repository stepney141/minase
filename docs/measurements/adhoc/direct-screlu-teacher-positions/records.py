"""Cross-check sampled labels against the v3 MNSD game headers and seven-byte entries."""

import json
import runpy
import struct
import sys
from collections import Counter
from hashlib import sha256
from pathlib import Path

import numpy as np

check = runpy.run_path(str(Path(__file__).with_name("check.py")))


def verify(gen, item, seed, r):
    raw = Path(item["path"]).read_bytes()
    assert sha256(raw).hexdigest() == item["sha256"]
    assert raw[:8] == b"MNSD\x03\0\0\0" and raw[112:120] == bytes(8)
    assert raw[8:40].rstrip(b"\0") == b"L1,L2,P0,P3,R1,E1,E3"
    assert raw[40:80] == b"f2eb705febe317229addc561ff8a0838c545e2eb"
    assert (
        raw[80:112].hex()
        == {
            1: "b2a0a450106bb3311f8ffe94f3bee17501347dabe93ecbc499827c66e07f0445",
            3: "736227caec4d391a73595b47be877dccb06a570baae18e0ca0030b2c0dba0129",
        }[gen]
    )
    budget, initial, games, entries = struct.unpack_from("<4Q", raw, 120)
    assert budget == 20000 and initial == seed
    assert len(raw) == 152 + 161 * games + 7 * entries
    headers = []
    k = 152
    for _ in range(games):
        number, origin, winner, reason, pad, start, length = struct.unpack_from("<IBBBBHI", raw, k)
        assert winner <= 2 and pad == 0 and length >= 1 and reason in range(1, 14)
        assert origin == 0
        headers.append((number, winner, reason, start, length, raw[k + 158], k + 161))
        k += 161 + 7 * length
    assert k == len(raw)
    records = np.array(headers)
    assert (np.diff(records[:, 0]) > 0).all()
    index = np.searchsorted(records[:, 0], r["game"])
    number, winner, reason, start, length, side, pos = records[index].T
    np.testing.assert_array_equal(number, r["game"])
    rel = r["ply"] - start
    assert (rel >= 0).all() and (rel + 1 < length).all()
    np.testing.assert_array_equal(side ^ (rel % 2), r["side"])
    np.testing.assert_array_equal(np.where(winner == 2, 1, 2 * (winner == r["side"])), r["outcome"])
    addr = pos + 7 * rel
    values = np.frombuffer(raw, dtype="u1")
    assert (values[addr + 4] & 15 == 0).all()
    np.testing.assert_array_equal(
        values[addr + 2] + 256 * values[addr + 3].astype(int), r["teacher"].astype("<u2")
    )
    adjudicated = reason == 13
    score = np.abs(r["teacher"].astype(int))
    large = np.abs(r["lead"]) >= 3000
    return Counter(
        games=games,
        adjudicated=int((records[:, 2] == 13).sum()),
        sample=len(np.unique(number)),
        sample_adjudicated=len(np.unique(number[adjudicated])),
        rows=len(r),
        rows_adjudicated=int(adjudicated.sum()),
        large=int(large.sum()),
        large_adjudicated=int((large & adjudicated).sum()),
        above=int((score >= 4250).sum()),
        above_adjudicated=int(((score >= 4250) & adjudicated).sum()),
        score4000=int((score >= 4000).sum()),
    )


def main(folder, logs, source, gen):
    spec = check["read"](source / str(gen) / "schedule.json")
    saved = check["read"](logs)[str(gen)]
    counts = Counter()
    for i, (item, seed) in enumerate(zip(spec["files"], saved["seeds"], strict=True)):
        counts.update(verify(gen, item, seed, check["rows"](folder / str(gen), i)))
    meta = check["read"](folder / f"checked-{gen}.json")
    assert counts["sample"] == meta["games"] and counts["rows"] == meta["positions"]
    summary = saved["totals"]
    assert counts["games"] == summary["games"] - summary["games_discarded_max_ply"]
    assert counts["adjudicated"] == summary["win_reason_evaluation_adjudication"]
    print(json.dumps(counts))


if __name__ == "__main__":
    main(*map(Path, sys.argv[1:4]), int(sys.argv[4]))
