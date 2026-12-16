"""Apply rank two's correction to rank one, only for unpromoted kirins."""

import json
import runpy
import struct
import subprocess
import sys
from hashlib import sha256
from pathlib import Path

import numpy as np


def build(base, dest, summary):
    lookup = runpy.run_path(
        str(base / "adhoc/direct-screlu-correction-and-piece-removal/source.py")
    )
    converter = runpy.run_path(
        str(base / "direct-screlu-evaluation/direct-screlu-evaluation-compatibility/convert.py")
    )
    static = runpy.run_path(str(base / "adhoc/direct-screlu-correction-by-piece/static.py"))
    state = static["BASE"]["O"]
    assert state == 45
    meta = json.loads(summary.read_bytes())
    assert meta["kinds"][19] == "Kirin"
    ranks = meta["rank_coefficients"][19]
    files = meta["file_coefficients"][19]
    raw = [lookup["payload"](name, dest) for name in ("before", "corrected")]
    pre, post = [lookup["sections"](r) for r in raw]
    assert [k for k in pre if pre[k] != post[k]] == ["linear_midgame"]
    start = pre["linear_midgame"]
    fitted = post["linear_midgame"]
    changed = list(fitted)

    def delta(rank, col):
        return round(8 * (ranks[min(rank, 6)] + files[min(abs(5 - col), abs(6 - col))]))

    for rank in range(12):
        for col in range(12):
            a = state * 144 + rank * 12 + col
            b = (state + 47) * 144 + (11 - rank) * 12 + col
            assert fitted[a] - start[a] == delta(rank, col) == start[b] - fitted[b]
            if rank == 0:
                # Keep each cell's native weight, changing only its additive correction.
                changed[a] = start[a] + (fitted[a + 12] - start[a + 12])
                changed[b] = start[b] + (fitted[b - 12] - start[b - 12])
                assert changed[a] - start[a] == delta(1, col) == start[b] - changed[b]
                assert changed[a] < fitted[a] and changed[b] > fitted[b]
    data = bytearray(raw[1])
    shifts = []
    for i, (a, b) in enumerate(zip(fitted, changed, strict=True)):
        if a != b:
            shifts.append(abs(a - b) / 8)
            struct.pack_into("<h", data, 192 + 4 * i, b)
    assert len(shifts) == 24
    data[144:176] = sha256(data[192:]).digest()
    assert lookup["sections"](data) == dict(post, linear_midgame=tuple(changed))
    table = converter["convert"](bytes(data))
    reference = converter["convert"](raw[1])
    key = sha256(table).hexdigest()
    src = sha256(reference).hexdigest()
    assert src == "d7a1edb63e8acab062eb24cc52fb137a610ffc8a94243c7a75f42c89e13f5451"
    assert key != src
    with (dest / (key + ".bin")).open("xb") as f:
        f.write(table)
    meta = dict(
        sha256=key,
        reference=src,
        changed=len(shifts),
        minimum=min(changed),
        maximum=max(changed),
        shifts=sorted(set(shifts)),
        rank4=changed[state * 144 + 3 * 12 : (state * 144) + 4 * 12],
        home=[(t[state * 144 + 4] / 8, t[state * 144 + 12 + 5] / 8) for t in (fitted, changed)],
    )
    return np.asarray(changed), np.asarray(fitted), np.asarray(post["linear_endgame"]), meta


def check(base, dest, summary, study, marker):
    table, fitted, end, meta = build(base, dest, summary)
    compat = runpy.run_path(
        str(base / "direct-screlu-evaluation/direct-screlu-evaluation-compatibility/compat.py")
    )
    static = runpy.run_path(str(base / "adhoc/direct-screlu-correction-by-piece/static.py"))
    engine = json.loads((study / "design.json").read_bytes())["subject"]
    exe = Path("target/match-cache", engine, "minase")
    assert (
        sha256(exe.read_bytes()).hexdigest()
        == "ec9183f1bffe0bfc872e97caa071c3b171fd58c3be8916cdc26ea649f56e9c5d"
    )
    data = (study / "turns.jsonl").read_bytes()
    assert (
        sha256(data).hexdigest()
        == "737983a6acde05f1e16157d49397cc964161bdf4df567d2d553c147993c20b59"
    )
    cases = list(map(json.loads, data.splitlines()))
    lines = [r["moves"] + tail for r in cases for tail in ([], [r["original"]], [r["alternative"]])]
    assert len(lines) == 570
    flags = subprocess.run(
        [marker],
        input="".join(" ".join(a) + "\n" for a in lines),
        text=True,
        capture_output=True,
        check=True,
    ).stdout.splitlines()
    cmd = "".join(compat["A"]["position_command"](a) + "state\neval\n" for a in lines)
    results = {}
    board_sets = []
    for tag, mid, parent in [
        ("reference", fitted, Path("data/direct-screlu-evaluation")),
        ("sha256", table, dest),
    ]:
        net = parent / (meta[tag] + ".bin")
        assert sha256(net.read_bytes()).hexdigest() == meta[tag]
        out = compat["run"](exe, net, "lishogi", cmd, 1)
        states = [s for s in out if s.startswith("state ")]
        v = {
            key: np.asarray(
                [int(row.split()[3]) for row in out if row.startswith("info string " + key + " ")]
            )
            for key in ("nonlinear", "linear", "evaluation")
        }
        expected = []
        for s, a, flag in zip(states, lines, flags, strict=True):
            _, _, rules, _, board, stm, _, status = s.split()
            assert (
                stm == "bw"[len(a) % 2] and status == "ongoing" and rules == "L1,L2,P0,P3,R1,E1,E3"
            )
            r = dict(board=board, player=len(a) % 2)
            total = static["component"](compat["A"]["pieces"], r, flag, mid, end, mid - fitted)[0]
            expected.append(int(total / 720))
        assert np.array_equal(v["linear"], expected)
        assert np.array_equal(np.clip(v["nonlinear"] + v["linear"], -28999, 28999), v["evaluation"])
        board_sets.append(states)
        results[tag] = v
    assert board_sets[0] == board_sets[1]
    assert np.array_equal(*(v["nonlinear"] for v in results.values()))
    advantage = {}
    for tag, values in results.items():
        child = -values["evaluation"].reshape(-1, 3)[:, 1:]
        advantage[tag] = child[:, 0] - child[:, 1]
    after = advantage["sha256"]
    before = advantage["reference"]
    assert np.sum(before > 0) == 187
    report = dict(
        positive=int(sum(after > 0)),
        ties=int(sum(after == 0)),
        reversed=int(sum((before > 0) & (after < 0))),
        before=int(sum(before > 0)),
        shifts=np.percentile(after - before, [0, 25, 50, 75, 100]).tolist(),
        quartiles=np.percentile(after, [0, 25, 50, 75, 100]).tolist(),
    )
    return dict(**meta, attribution=report)


if __name__ == "__main__":
    print(json.dumps(check(*map(Path, sys.argv[1:])), allow_nan=False))
