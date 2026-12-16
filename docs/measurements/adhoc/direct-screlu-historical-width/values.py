"""Check the historical width comparison from the saved weights and input metadata."""

import json
import runpy
import struct
import sys
from hashlib import sha256
from pathlib import Path

import numpy as np

BASE = Path("data/nnue-generation-reset/gen-2")
DIRECTORIES = {128: BASE / "train-width128", 256: BASE / "volume/full/train"}


def metadata():
    assert (BASE / "train/nnue.bin").read_bytes() == (DIRECTORIES[256] / "nnue.bin").read_bytes()
    common = []
    for h, d in DIRECTORIES.items():
        cfg = json.loads((d / "config.json").read_bytes())
        args = cfg["arguments"]
        settings = cfg["settings"]
        assert settings.pop("width") == args.pop("width") == h
        assert args.pop("validation_interval") == {128: 1000, 256: 0}[h]
        assert Path(args.pop("output_dir")).resolve() == d.resolve()
        assert len(cfg["inputs"]["files"]) == 37
        assert settings["head"] == "pairwise-l16-l32"
        summary = json.loads((d / "summary.json").read_bytes())
        assert summary["best_epoch"] == {128: 3, 256: 2}[h]
        common.append([cfg["inputs"], args, settings, summary["quantization"]["indices_sha256"]])
    assert common[0] == common[1]


def restore(h, checkpoint, network):
    raw = network.read_bytes()
    assert raw[:8] == b"MNUE\x05\x00\x00\x00"
    assert (
        raw[8:104].rstrip(b"\x00")
        == f"features=P;ft={h};linear=tapered2;head=pairwise-l16-l32".encode()
    )
    assert sha256(raw[192:]).digest() == raw[144:176]
    pos = 192
    real = {}
    quant = {}

    def read(key, mat, scale, dtype):
        nonlocal pos
        arr = np.frombuffer(raw, dtype=dtype, count=mat.size, offset=pos)
        assert np.isfinite(mat).all()
        assert np.array_equal(arr, np.rint(mat.ravel() * scale)), key
        pos += arr.nbytes
        real[key] = mat
        quant[key] = arr.astype(np.int64).reshape(mat.shape)

    with np.load(checkpoint, allow_pickle=False) as f:

        def val(key):
            return f["weights." + key].astype(float)

        scale = float(f["cp_per_logit"].item())
        assert int(f["width"].item()) == h and struct.unpack_from("<If", raw, 104) == (h, scale)
        t = np.arange(13680)
        idx = t // 12 * 6 + np.minimum(t % 12, 11 - t % 12)
        read("linear", val("linear.weight")[idx], 8, "<i2")
        pos += 47 * 4
        ft = val("ft.embedding.weight")[idx]
        flip = t % 12 >= 6
        ft[flip] = np.roll(ft[flip], h // 2, axis=1)
        read("ft", ft, 255, "<i2")
        read("input_bias", np.tile(val("head.biases"), 2), 255, "<i4")
        read("direct", np.tile(val("head.output_weights"), (1, 2)).reshape(h), 4096, "<i2")
        read("bias", val("head.output_bias"), 127 * 4096, "<i4")
        read("w1", np.tile(val("head.hidden1_weights"), (1, 1, 2)).reshape(15, h), 256, "<i2")
        read("b1", val("head.hidden1_biases"), 127 * 256, "<i4")
        read("w2", val("head.hidden2_weights"), 256, "<i2")
        read("b2", val("head.hidden2_biases"), 127 * 256, "<i4")
        read("output", val("head.hidden2_output"), 4096, "<i2")
    assert pos == len(raw)
    return real, quant, scale


def score(p, indices, q, scale, integer):
    h = p["ft"].shape[1]
    qty = len(indices)
    dtype = p["ft"].dtype
    x = np.empty((qty, 2 * h), dtype=dtype)
    lin = np.empty((qty, 2), dtype=dtype)
    for i, (us, them) in enumerate(indices):
        x[i, :h] = p["ft"][us].sum(axis=0) + p["input_bias"]
        x[i, h:] = p["ft"][them].sum(axis=0) + p["input_bias"]
        lin[i] = p["linear"][us].sum(axis=0)
    sat = (x >= (255 if integer else 1)).mean(axis=1)
    quarter = x.clip(0, 255 if integer else 1).reshape(qty, 4, 2, h // 4)
    a = (quarter[:, :, 0] * quarter[:, :, 1]).reshape(qty, h)
    if integer:
        a = a >> 9
    z = a @ p["w1"].T + p["b1"]
    if integer:
        u = np.hstack([np.minimum(127, (z * z) >> 23), (z >> 8).clip(0, 127)])
    else:
        u = np.hstack([np.minimum(1, (127 / 128) * z * z), z.clip(0, 1)])
    out = u @ p["w2"].T + p["b2"]
    y = (out >> 8).clip(0, 127) if integer else out.clip(0, 1)
    nonlinear = a @ p["direct"] + y @ p["output"] + p["bias"]
    lin = q * lin[:, 0] + (90 - q) * lin[:, 1]
    if integer:
        factor = round(scale * 65536 / (127 * 4096))
        total = np.trunc(lin / 720).astype(np.int64) + ((nonlinear * factor + 32768) >> 16)
        total = total.clip(-28999, 28999)
    else:
        total = lin / 90 + scale * nonlinear
    cap = 127 if integer else 1
    return {
        "total": total,
        "first": sat,
        "square": (u[:, :15] >= cap).mean(axis=1),
        "clipped": (u[:, 15:] >= cap).mean(axis=1),
        "last": (y >= cap).mean(axis=1),
        "zero": (y == 0).mean(axis=1),
    }


def run(folder, quant, app):
    metadata()
    rows, _ = runpy.run_path(str(app / "score.py"))["read"]()
    entries = [json.loads(t) for t in (quant / "comparison.jsonl").open()]
    assert len(entries) == len(rows) == 12127
    indices = [tuple(np.array(a, dtype=int) for a in r["indices"]) for r in entries]
    q = np.clip(np.array([r["pieces"] for r in entries]) - 2, 0, 90)
    reference = np.loadtxt(folder / "ints.txt", dtype=np.int64)
    assert reference.shape == (len(entries), 2)
    for j, width in enumerate(DIRECTORIES):
        fp, integer, scale = restore(
            width, DIRECTORIES[width] / "best.npz", DIRECTORIES[width] / "nnue.bin"
        )
        f = score(fp, indices, q, scale, False)
        z = score(integer, indices, q, scale, True)
        np.testing.assert_array_equal(reference[:, j], z["total"])
        np.savez(
            folder / f"{width}.npz",
            **f,
            integer=z["total"],
            post_last=z["last"],
            post_first=z["first"],
        )
        print(width, scale, len(entries), flush=True)


if __name__ == "__main__":
    run(*map(Path, sys.argv[1:]))
