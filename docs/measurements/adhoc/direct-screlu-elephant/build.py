"""Exchange only the unpromoted drunk elephant entries in the U and C networks."""

import json
import runpy
import struct
import sys
from hashlib import sha256
from pathlib import Path


def build(measurements, archive, positions, out, common):
    before, stages, shift = common["delta"](positions)
    convert = runpy.run_path(
        str(
            measurements
            / "direct-screlu-evaluation/direct-screlu-evaluation-compatibility/convert.py"
        )
    )["convert"]
    indices = {i for i in range(len(shift)) if i // 144 % 47 == 39}
    assert len(indices) == 288 and max(indices) < 13536
    roles = {
        "u": set(),
        "ue": indices,
        "ce": set(range(len(shift))) - indices,
        "c": set(range(len(shift))),
    }
    weights = {}
    files = {}
    for name, rows in roles.items():
        mask = [value if i in rows else 0 for i, value in enumerate(shift)]
        common["symmetry"](mask)
        body = bytearray(before)
        for i in rows:
            struct.pack_into("<h", body, 192 + 4 * i, stages[2 * i] + mask[i])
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
            weights["u"], weights["ue"], weights["ce"], weights["c"], strict=True
        )
    )
    assert len({f["sha256"] for f in files.values()}) == 4
    return files, weights


def main(m, archive, positions, fixed, out, app, choose, usi):
    assert __debug__
    check = runpy.run_path(str(fixed / "check.py"))
    files, weights = build(m, archive, positions, out, check["build"])
    api = runpy.run_path(str(usi))
    tool = runpy.run_path(str(app / "score.py"))
    engine = runpy.run_path(str(choose))["engine"]
    evaluate = runpy.run_path(str(archive / "static-adjustment/measure.py"))["evaluate"]
    program = tool["command"]
    meta = json.loads((archive / "combined.json").read_bytes())
    assert program.parent.name == meta["commit"]
    check["read"](
        program, "7c96519496e3dcb0e87c269a28eed76d7557aac361a9f237085c9eae6373f24d"
    )
    raw = check["read"](
        positions / "comparison.jsonl",
        "6d786b1d74d3c7438bf13add327391c34cb7dc4fecc32a8cb401fe2c2224f7e1",
    )
    data = [json.loads(x) for x in raw.splitlines()]
    rows, _ = tool["read"]()
    assert len(rows) == len(data) == 12127
    scores = {}
    for arm in ("u", "ue", "ce", "c"):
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
            x != y
            for x, y in zip(r["evaluation"], scores["u"]["evaluation"], strict=True)
        )
    print(json.dumps(files))


if __name__ == "__main__":
    main(*map(Path, sys.argv[1:]))
