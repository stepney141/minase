"""Run one predeclared comparison arm and retain every completed validation checkpoint."""

import json
import os
import shutil
import subprocess
import sys
import time
from hashlib import sha256
from pathlib import Path
from zipfile import ZipFile


def read(path):
    return json.loads(path.read_bytes())


def digest(path):
    return sha256(path.read_bytes()).hexdigest()


def inputs(policy, source):
    original = source / "train/config.json"
    assert digest(original) == policy["original_config"]
    files = read(original)["inputs"]["files"]
    assert len(files) == 129
    paths = [source / f"teacher/book-{i}.mnsd" for i in range(129)]
    for given, saved in zip(paths, files, strict=True):
        assert given.is_file() and given.name == Path(saved["path"]).name
    ordered = "".join(f["sha256"] + "\n" for f in files)
    assert sha256(ordered.encode()).hexdigest() == policy["inputs"]
    return paths


def command(base, source, p, arm):
    seed, horizon = p["runs"][arm]
    trainer = base / "minase-trainer"
    files = inputs(p, source)
    length = horizon / p["steps"]
    assert length * p["steps"] == horizon
    return list(
        map(
            str,
            [
                trainer,
                "nnue",
                "train",
                "layerstack",
                "--data",
                *files,
                "--rules",
                "lishogi",
                "--teacher-cp-per-logit",
                p["k_t"],
                "--lambda",
                1.0,
                "--batch",
                p["batch"],
                "--batches-per-superbatch",
                p["steps"],
                "--superbatches",
                p["blocks"],
                "--validation-superbatches",
                p["validation_every"],
                "--lr-schedule",
                f"cosine:{length}:0.027",
                "--seed",
                seed,
                "--device",
                "cuda",
                "--threads",
                p["threads"],
                "--buckets",
                p["buckets"],
                "--bucket-positions",
                p["bucket_positions"],
                "--scratch-dir",
                base / "scratch",
                "--output-dir",
                base / arm,
            ],
        )
    )


def progress(path):
    with ZipFile(path) as z:
        raw = z.read("meta.npy")
    assert raw[:8] == b"\x93NUMPY\x01\x00"
    meta = json.loads(raw[10 + int.from_bytes(raw[8:10], "little") :])
    return meta["progress"]


def snapshot(arm, folder, index, policy):
    latest = arm / "latest.npz"
    if not latest.exists():
        return index
    # The trainer writes a new file and renames it only when the checkpoint is complete.
    before = latest.stat()
    if index and (folder / f"{index - 1}.npz").stat().st_ino == before.st_ino:
        return index
    info = progress(latest)
    k = info["completed_superbatches"]
    assert info["completed_steps"] == k * policy["steps"]
    if k == index - 1 and k == policy["blocks"]:
        return index
    assert k == index and 0 <= k <= policy["blocks"], (k, index)
    target = folder / f"{k}.npz"
    os.link(latest, target)
    assert progress(target) == info
    print("checkpoint", k, info["completed_steps"], digest(target), flush=True)
    return index + 1


def run(base, source, policy, arm):
    seed, horizon = policy["runs"][arm]
    cmd = command(base, source, policy, arm)
    assert digest(Path(cmd[0])) == policy["trainer"]
    path = base / arm
    scratch = base / "scratch"
    assert scratch.is_dir() and not any(scratch.iterdir())
    assert not path.exists()
    n, v = policy["training"], policy["validation"]
    assert 138 * (2 * n + v) + 5 * n < policy["scratch_upper_bytes"]
    assert shutil.disk_usage(scratch).free > policy["scratch_upper_bytes"] + 30_000_000_000
    folder = base / (arm + "-checkpoints")
    folder.mkdir()
    with (folder / "command.json").open("x") as f:
        json.dump(cmd, f, indent=2)
    print("start", arm, seed, horizon, time.time(), flush=True)
    index = peak = 0
    with (folder / "trainer.log").open("x") as log, (folder / "resources.tsv").open("x") as res:
        print("unix_time\tscratch_bytes\tfree_bytes\tboundaries", file=res)
        with subprocess.Popen(cmd, stdout=log, stderr=subprocess.STDOUT) as train:
            while train.poll() is None:
                index = snapshot(path, folder, index, policy)
                try:
                    used = sum(
                        item.stat().st_size for item in scratch.rglob("*") if item.is_file()
                    )
                except FileNotFoundError as err:
                    # Files are unlinked at the end of each epoch during the scan.
                    print("scratch changed during sample", err, flush=True)
                    time.sleep(2)
                    continue
                peak = max(peak, used)
                print(
                    time.time(),
                    used,
                    shutil.disk_usage(scratch).free,
                    index,
                    sep="\t",
                    file=res,
                    flush=True,
                )
                time.sleep(2)
            assert train.returncode == 0, train.returncode
    index = snapshot(path, folder, index, policy)
    assert index == policy["blocks"] + 1 and peak <= policy["scratch_upper_bytes"]
    assert not any(scratch.iterdir())
    assert read(path / "summary.json")["status"] == "candidate"
    print("finished", arm, peak, shutil.disk_usage(scratch).free, time.time(), flush=True)


if __name__ == "__main__":
    assert __debug__ and len(sys.argv) == 3
    base = Path(sys.argv[1]).resolve()
    run(
        base,
        Path("data/nnue-generation-iteration/gen-3").resolve(),
        read(base / "policy.json"),
        sys.argv[2],
    )
