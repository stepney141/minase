"""Re-export the selected and last checkpoints without modifying their weights."""

import json
import subprocess
import sys
from hashlib import sha256
from pathlib import Path
from zipfile import ZipFile

import numpy as np


def export(check, out, source, step):
    converted = out / (source.stem + ".npz")
    with ZipFile(source) as old, ZipFile(converted, "x") as new:
        assert old.namelist().count("meta.npy") == 1
        for key in old.namelist():
            data = old.read(key)
            if key == "meta.npy":
                assert data.count(b'"feature_set":"P"') == 2
                data = data.replace(b'"feature_set":"P"', b'"feature_set":"A"')
            new.writestr(key, data)
    with np.load(source, allow_pickle=False) as a, np.load(converted, allow_pickle=False) as b:
        assert a.files == b.files
        for name in a.files:
            if name == "meta":
                assert (
                    a[name].tobytes().replace(b'"feature_set":"P"', b'"feature_set":"A"')
                    == b[name].tobytes()
                )
            else:
                assert np.array_equal(a[name], b[name])
        meta = json.loads(a["meta"].tobytes())
        assert int(a["step"].item()) == step == meta["progress"]["completed_steps"]
        assert meta["progress"]["completed_superbatches"] * 2890 == step
        assert (
            meta["progress"]["config"]["settings"]
            == json.loads((source.parent / "config.json").read_bytes())["settings"]
        )
    path = converted.with_suffix(".bin")
    subprocess.run([check, converted, path], check=True)
    return path.read_bytes()


def main(check, out, archive):
    x = json.loads((archive / "weights.json").read_bytes())["x"]
    src = Path(x["source"])
    assert sha256((src / "config.json").read_bytes()).hexdigest() == x["config_sha256"]
    raw = json.loads((src / "summary.json").read_bytes())
    assert raw["selected_superbatch"] == 4 and raw["completed_superbatches"] == 6
    saved = {}
    for kind, step in [("best", 11560), ("latest", 17340)]:
        source = src / (kind + ".npz")
        assert (x["steps"] if kind == "best" else raw["completed_steps"]) == step
        data = export(check, out, source, step)
        baseline = (archive / (x["sha256"] + ".bin")).read_bytes()
        if kind == "best":
            assert data == baseline
        else:
            assert data[:214] == baseline[:214] and data != baseline
        digest = sha256(data).hexdigest()
        (out / (kind + ".bin")).rename(out / (digest + ".bin"))
        saved[kind] = dict(
            steps=step, source_sha256=sha256(source.read_bytes()).hexdigest(), sha256=digest
        )
    print(json.dumps(saved, indent=2, sort_keys=True))


if __name__ == "__main__":
    main(*map(Path, sys.argv[1:]))
