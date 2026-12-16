"""Match positions, labels and models to the independent validation replay."""

import hashlib
import json
import sys
from pathlib import Path

import numpy as np

SCALE = 733.1159421542734
KEYS = ["x", "xl", "e2", "y", "e22", "y2", "g"]
DTYPE = np.dtype(
    [
        ("index", "<u8"),
        ("game", "<u4"),
        ("ply", "<u2"),
        ("teacher", "<i2"),
        ("lead", "<i4"),
        ("near", "u1"),
        ("defend", "u1"),
        ("ours", "u1"),
        ("theirs", "u1"),
        ("number", "u1"),
        ("opponent", "u1"),
        ("side", "u1"),
        ("outcome", "u1"),
        ("scores", [("real", "<f8"), ("integer", "<i4")], len(KEYS)),
    ]
)


def read(path):
    return json.loads(path.read_bytes())


def probability(score):
    return 1 / (1 + np.exp(-np.asarray(score, dtype=float) / SCALE))


def losses(r):
    target = probability(r["teacher"]).astype(np.float32)[:, None]
    return np.stack(
        [(probability(r["scores"][name]) - target) ** 2 for name in ("real", "integer")], axis=2
    )


def rows(folder, index):
    path = folder / f"{index}.bin"
    assert path.stat().st_size % DTYPE.itemsize == 0
    return np.fromfile(path, dtype=DTYPE)


def verify(r, group):
    assert np.isfinite(r["scores"]["real"]).all()
    assert np.max(np.abs(r["scores"]["integer"])) <= 28999
    assert np.all(np.abs(r["teacher"].astype(int)) < 29000)
    assert all(np.all((r[key] >= 1) & (r[key] <= 2)) for key in ("ours", "theirs"))
    assert np.all(r["ours"] + r["near"] <= r["number"])
    assert np.all(r["theirs"] + r["defend"] <= r["opponent"])
    assert (r["game"][1:] >= r["game"][:-1]).all()
    assert (r["index"][1:] > r["index"][:-1]).all()
    same = r["game"][1:] == r["game"][:-1]
    assert (r["ply"][1:][same] > r["ply"][:-1][same]).all()
    for field in (
        np.bitwise_xor(r["ply"] % 2, r["side"]),
        np.where(r["side"] == 0, r["outcome"], 2 - r["outcome"]),
    ):
        assert (field[1:][same] == field[:-1][same]).all()
    errors = losses(r)
    selected = [KEYS.index(k) for k in group["keys"]]
    for i, observed in enumerate(group["groups"]):
        mask = np.searchsorted([1500, 3000], np.abs(r["teacher"]), side="right") == i
        assert mask.sum() == observed["count"] > 0
        values = errors[mask].sum(axis=0)[selected]
        np.testing.assert_allclose(values, observed["squared_error"], rtol=1e-11, atol=1e-10)


def main(verify_root, out, generation):
    assert __debug__ and generation in (1, 3)
    inp = verify_root / str(generation)
    weights = read(verify_root / "1" / "schedule.json")["models"]
    assert [m["key"] for m in weights] == KEYS
    spec = read(inp / "schedule.json")
    by_name = {m["key"]: m["sha256"] for m in weights}
    assert all(by_name[m["key"]] == m["sha256"] for m in spec["models"])
    hashes = [
        {v["sha256"] for v in read(verify_root / str(i) / "schedule.json")["files"]} for i in (1, 3)
    ]
    assert list(map(len, hashes)) == [43, 129] and hashes[0].isdisjoint(hashes[1])
    meta = read(inp / "results.json")
    folder = out / str(generation)
    header, *logs, indices = map(json.loads, (inp / "measurements.jsonl").read_bytes().splitlines())
    assert header["keys"] == [m["key"] for m in spec["models"]]
    h = hashlib.sha256()
    offset = games = count = 0
    for i, (file, log) in enumerate(zip(spec["files"], logs, strict=True)):
        assert log["sha256"] == file["sha256"]
        train, valid = log["counts"]
        r = rows(folder, i)
        assert len(r) == valid and r["index"][-1] < train + valid
        h.update((r["index"] + np.uint64(offset)).astype("<u8").tobytes())
        offset += train + valid
        games += len(np.unique(r["game"]))
        count += len(r)
        verify(r, {**header, **log})
    assert count == meta["total"]["count"]
    assert (
        h.hexdigest() == indices["validation_indices_sha256"] == meta["validation_indices_sha256"]
    )
    print(json.dumps(dict(files=len(logs), games=games, positions=count, indices=h.hexdigest())))


if __name__ == "__main__":
    main(Path(sys.argv[1]), Path(sys.argv[2]), int(sys.argv[3]))
