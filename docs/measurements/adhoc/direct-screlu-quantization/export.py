"""Use the existing last checkpoint. Change only the documented P-to-A metadata spelling."""

import json
import runpy
import subprocess
import sys
from hashlib import sha256
from pathlib import Path
from zipfile import ZipFile

import numpy as np


def checkpoint(dest):
    train = Path("data/nnue-generation-iteration/gen-3/train")
    cfg = json.loads((train / "summary.json").read_bytes())
    assert cfg["selected_superbatch"] == cfg["completed_superbatches"] == 8
    old = train / "latest.npz"
    assert (
        sha256(old.read_bytes()).hexdigest()
        == "d3a22937acc3fc0bf9ae300a770cb6a4f7461f0fe77f0821c8a3fcffab6b3b0e"
    )
    with ZipFile(old) as before, ZipFile(dest, "x") as after:
        assert before.namelist().count("meta.npy") == 1
        for key in before.namelist():
            content = before.read(key)
            if key == "meta.npy":
                assert content.count(b'"feature_set":"P"') == 2
                content = content.replace(b'"feature_set":"P"', b'"feature_set":"A"')
            after.writestr(key, content)
    with np.load(old, allow_pickle=False) as before, np.load(dest, allow_pickle=False) as after:
        assert before.files == after.files
        for k in before.files:
            if k == "meta":
                assert (
                    before[k].tobytes().replace(b'"feature_set":"P"', b'"feature_set":"A"')
                    == after[k].tobytes()
                )
            else:
                assert np.array_equal(before[k], after[k])
        assert int(before["step"].item()) == cfg["completed_steps"]


def run(values, check, folder, source):
    script = runpy.run_path(str(source / "score.py"))
    cases, _ = script["read"]()
    prior = json.loads((values / "gen3.json").read_bytes())["evaluation"]
    net = Path(
        json.loads(Path("data/matches", script["cases"][0][1], "manifest.json").read_bytes())[
            "baseline"
        ]["options"][0][1]
    )
    assert (
        net.stem
        == sha256(net.read_bytes()).hexdigest()
        == "415020879b9086772acb168397dfa406a1432350c151f87b635b3f271153d1a9"
    )
    data = "".join(
        json.dumps(dict(moves=r["moves"], integer=v)) + "\n"
        for r, v in zip(cases, prior, strict=True)
    )
    tmp = folder / "gen3.npz"
    checkpoint(tmp)
    with (folder / "comparison.jsonl").open("x") as out:
        subprocess.run([check, tmp, net], text=True, input=data, stdout=out, check=True)


if __name__ == "__main__":
    run(*map(Path, sys.argv[1:]))
