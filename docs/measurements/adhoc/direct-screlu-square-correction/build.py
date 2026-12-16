"""Split each opening adjustment into an occupancy-weighted level and a square residual."""

import json
import runpy
import struct
import sys
from fractions import Fraction
from hashlib import sha256
from pathlib import Path


def split(measurements, census, shift):
    source = measurements / "adhoc/direct-screlu-correction-by-piece/static.py"
    mapping = runpy.run_path(str(source))["BASE"]
    raw = census.read_bytes()
    assert (
        sha256(raw).hexdigest()
        == "d418851ff6ec126333e98d6defc416dc9d4330d4863fd14085fddd172e1ddd37"
    )
    counts = json.loads(raw)["counts"]["nnue_now"]
    assert {i // 144 for i in range(6768) if shift[i]} == set(mapping.values())
    level = [0] * len(shift)
    summary = {}
    for piece, state in mapping.items():
        entries = []
        for i in range(144):
            # The census is stored by file from 1. The weights are by rank, file 12 first.
            f, r = divmod(i, 12)
            own = state * 144 + r * 12 + (11 - f)
            other = (state + 47) * 144 + (11 - r) * 12 + (11 - f)
            assert shift[own] == -shift[other]
            n = sum(counts[t][piece.lower()][i] for t in ("0", "1"))
            assert n >= 0
            entries.append((own, other, n))
        total = sum(n for _, _, n in entries)
        numerator = sum(n * shift[a] for a, _, n in entries)
        value = round(Fraction(numerator, total))
        for a, b, _ in entries:
            level[a] = value
            level[b] = -value
        assert abs(numerator - total * value) * 2 <= total
        summary[piece] = [state, total, numerator, value]
    assert len(summary) == 21 and summary["H"][1::2] == [126453, 1159]
    remainder = [v - m for v, m in zip(shift, level, strict=True)]
    return {"u": [0] * len(shift), "avg": level, "pos": remainder, "c": shift}, summary


def build(measurements, archive, positions, out, common, census):
    before, stages, shift = common["delta"](positions)
    convert = runpy.run_path(
        str(
            measurements
            / "direct-screlu-evaluation/direct-screlu-evaluation-compatibility/convert.py"
        )
    )["convert"]
    roles, summary = split(measurements, census, shift)
    weights, files = {}, {}
    for name, mask in roles.items():
        common["symmetry"](mask)
        body = bytearray(before)
        for i, v in enumerate(mask):
            struct.pack_into("<h", body, 192 + 4 * i, stages[2 * i] + v)
        body[144:176] = sha256(body[192:]).digest()
        w = struct.unpack_from("<27360h", body, 192)
        assert (
            w[1::2] == stages[1::2]
            and body[192 + 4 * len(shift) :] == before[192 + 4 * len(shift) :]
        )
        assert [y - x for x, y in zip(stages[::2], w[::2], strict=True)] == mask
        weights[name] = w
        blob = convert(bytes(body))
        digest = sha256(blob).hexdigest()
        if name in ("u", "c"):
            assert digest == common["SOURCE"][name]
            assert (archive / (digest + ".bin")).read_bytes() == blob
        else:
            with (out / (digest + ".bin")).open("xb") as f:
                f.write(blob)
        files[name] = {"sha256": digest, "changed": sum(bool(x) for x in mask)}
    assert all(
        a + d == b + c
        for a, b, c, d in zip(
            weights["u"], weights["avg"], weights["pos"], weights["c"], strict=True
        )
    )
    assert len({f["sha256"] for f in files.values()}) == 4
    return files, weights, summary


def main(m, archive, positions, fixed, out, app, choose, usi, census):
    assert __debug__
    check = runpy.run_path(str(fixed / "check.py"))
    files, weights, summary = build(m, archive, positions, out, check["build"], census)
    api = runpy.run_path(str(usi))
    tool = runpy.run_path(str(app / "score.py"))
    engine = runpy.run_path(str(choose))["engine"]
    evaluate = runpy.run_path(str(archive / "static-adjustment/measure.py"))["evaluate"]
    program = tool["command"]
    meta = json.loads((archive / "combined.json").read_bytes())
    assert program.parent.name == meta["commit"]
    check["read"](program, "7c96519496e3dcb0e87c269a28eed76d7557aac361a9f237085c9eae6373f24d")
    raw = check["read"](
        positions / "comparison.jsonl",
        "6d786b1d74d3c7438bf13add327391c34cb7dc4fecc32a8cb401fe2c2224f7e1",
    )
    data = [json.loads(x) for x in raw.splitlines()]
    rows, _ = tool["read"]()
    assert len(rows) == len(data) == 12127
    scores = {}
    for arm in ("u", "avg", "pos", "c"):
        folder = archive if arm in ("u", "c") else out
        r = check["score"](
            engine,
            api,
            evaluate,
            program,
            folder,
            files[arm]["sha256"],
            "u",
            rows,
            data,
            weights[arm],
            8,
        )
        if scores:
            for key in ("nonlinear", "state"):
                assert r[key] == scores["u"][key]
        scores[arm] = r
        files[arm]["n"] = len(rows)
        files[arm]["different"] = sum(
            x != y for x, y in zip(r["evaluation"], scores["u"]["evaluation"], strict=True)
        )
    print(json.dumps({**files, "levels": summary}))


if __name__ == "__main__":
    main(*map(Path, sys.argv[1:]))
