"""Reconstruct and compare four saved heads for the same audited turns."""

import json
import runpy
import struct
import sys
from hashlib import sha256
from pathlib import Path

import numpy as np

NAMES = ["d0b", "d2", "s1", "s2"]
HEADS = ["direct-screlu", "direct-screlu-phase2", "screlu-hidden16", "screlu-hidden16-phase2"]
BASE = Path("data/nnue-hidden-layer-train")


def metadata():
    common = []
    for i, name in enumerate(NAMES):
        d = BASE / name
        config = json.loads((d / "config.json").read_bytes())
        inputs = config["inputs"]
        assert len(inputs["files"]) == 30
        settings = config["settings"]
        params = config["arguments"]
        assert settings.pop("head") == params.pop("head") == HEADS[i]
        assert settings["width"] == 128 and settings["seed"] == 1
        assert Path(params.pop("output_dir")).name == name
        common.append((inputs, settings, params))
        metrics = json.loads((d / "summary.json").read_bytes())
        assert metrics["best_epoch"] == [2, 2, 1, 1][i]
    assert common.count(common[0]) == 4


def unpack(d, head):
    raw = (d / "nnue.bin").read_bytes()
    tag = f"features=P;ft=128;linear=tapered2;head={head}"
    assert raw[:8] == b"MNUE\x05\x00\x00\x00" and raw[8:104].rstrip(b"\x00") == tag.encode()
    assert sha256(raw[192:]).digest() == raw[144:176]
    pos = 192
    floating = {}
    quantized = {}

    def read(name, params, scale, dtype):
        nonlocal pos
        assert np.isfinite(params).all()
        val = np.frombuffer(raw, dtype=dtype, count=params.size, offset=pos)
        assert np.array_equal(val, np.rint(params.ravel() * scale)), name
        pos += val.nbytes
        floating[name] = params
        quantized[name] = val.reshape(params.shape).astype(np.int64)

    with np.load(d / "best.npz", allow_pickle=False) as f:

        def value(name):
            return f["weights." + name].astype(float)

        def expand(name):
            return np.tile(value("head." + name).reshape(-1, 2, 64), (1, 1, 2)).reshape(-1, 256)

        scale = float(f["cp_per_logit"].item())
        assert struct.unpack_from("<If", raw, 104) == (128, scale)
        idx = np.arange(13680)
        row = idx // 12 * 6 + np.minimum(idx % 12, 11 - idx % 12)
        read("linear", value("linear.weight")[row], 8, "<i2")
        pos += 47 * 4  # Material values for search, not static evaluation.
        ft = value("ft.embedding.weight")[row]
        flip = idx % 12 >= 6
        ft[flip] = np.roll(ft[flip], 64, axis=1)
        read("ft", ft, 127, "<i2")
        read("bias", np.tile(value("head.biases"), 2), 127, "<i4")
        suffixes = ["", "_end"] if head.endswith("phase2") else [""]
        for suffix in suffixes:
            read("w" + suffix, expand("output_weights" + suffix).reshape(256), 4096, "<i2")
            read("b" + suffix, value("head.output_bias" + suffix), 127 * 4096, "<i4")
        if "hidden" in head:
            read("hidden", expand("hidden_weights"), 64, "i1")
            read("offset", value("head.hidden_biases"), 127 * 64, "<i4")
            for suffix in suffixes:
                read("out" + suffix, value("head.hidden_output" + suffix), 4096, "<i2")
    assert pos == len(raw)
    return floating, quantized, scale, suffixes


def score(params, scale, ends, q, indices, integer):
    typed = params["ft"].dtype
    lin = np.empty((len(q), 2), dtype=typed)
    x = np.empty((len(q), 256), dtype=typed)
    for i, (us, them) in enumerate(indices):
        lin[i] = params["linear"][us].sum(axis=0)
        x[i, :128] = params["ft"][us].sum(axis=0) + params["bias"]
        x[i, 128:] = params["ft"][them].sum(axis=0) + params["bias"]
    if integer:
        activated = (x.clip(0, 127) ** 2) >> 7
    else:
        activated = x.clip(0, 1) ** 2
    sat = {"input": (x >= (127 if integer else 1)).mean(axis=1)}
    if "hidden" in params:
        z = activated @ params["hidden"].T + params["offset"]
        if integer:
            z = z >> 6
        h = z.clip(0, 127 if integer else 1)
        sat["hidden_upper"] = (h >= (127 if integer else 1)).mean(axis=1)
        sat["hidden_lower"] = (h == 0).mean(axis=1)
    outputs = []
    for suffix in ends:
        out = activated @ params["w" + suffix] + params["b" + suffix]
        if "hidden" in params:
            out += h @ params["out" + suffix]
        outputs.append(out)
    mix = q * outputs[0] + (90 - q) * outputs[-1]
    table = q * lin[:, 0] + (90 - q) * lin[:, 1]
    if integer:
        factor = round(scale * 65536 / (127 * 4096))
        nonlinear = ((mix // 90) * factor + 32768) >> 16
        linear = np.trunc(table / 720).astype(np.int64)
        assert ((abs(linear + nonlinear)) <= 28999).all()
    else:
        nonlinear = mix * scale / 90
        linear = table / 90
    return dict(total=linear + nonlinear, linear=linear, **sat)


def compute(records, reference, folder):
    assert reference.shape == (len(records), 4)
    indices = [tuple(np.array(a, dtype=int) for a in row["indices"]) for row in records]
    pieces = np.array([r["pieces"] for r in records])
    q = np.clip(pieces - 2, 0, 90)
    for j, (name, head) in enumerate(zip(NAMES, HEADS, strict=True)):
        f, z, scale, ends = unpack(BASE / name, head)
        real = score(f, scale, ends, q, indices, False)
        ints = score(z, scale, ends, q, indices, True)
        np.testing.assert_array_equal(ints["total"], reference[:, j])
        # Change just the linear term of a frozen model. The nonlinear part
        # keeps its actual phase, even for the two phase-dependent outputs.
        table = np.stack([f["linear"][us].sum(axis=0) for us, _ in indices])
        residual = real["total"] - real["linear"]
        np.savez(
            folder / f"{name}.npz",
            integer=ints["total"],
            quantized_upper=ints["input"],
            early=table[:, 0] + residual,
            late=table[:, 1] + residual,
            **real,
        )
        print(name, len(q), np.max(abs(ints["total"] - real["total"])), flush=True)


def run(folder, legacy, app):
    metadata()
    rows, _ = runpy.run_path(str(app / "score.py"))["read"]()
    with (legacy / "comparison.jsonl").open() as stream:
        records = [json.loads(l) for l in stream]
    assert len(records) == len(rows)
    reference = np.loadtxt(folder / "integers.txt", dtype=np.int64)
    compute(records, reference, folder)


if __name__ == "__main__":
    run(*map(Path, sys.argv[1:]))
