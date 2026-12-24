"""Train one real DDP update while observing provenance and elapsed-time boundaries."""

from contextlib import nullcontext
import hashlib
import os
from pathlib import Path
import platform
import sys
from types import SimpleNamespace
from unittest.mock import patch

from minase_zero import train
from minase_zero.__main__ import main


if __name__ == "__main__":
    rank_measurements = sys.argv[1:2] == ["rank-measurements"]
    if rank_measurements:
        del sys.argv[1]
    rank = int(os.environ["RANK"])
    input_paths = {Path(sys.argv[sys.argv.index(flag) + 1]).resolve() for flag in ("--init", "--latest-data")}
    digest = hashlib.file_digest
    seconds = 100.0

    def guard_environment(probe):
        def read():
            if rank != 0:
                raise AssertionError(f"rank {rank} queried provenance environment")
            return probe()
        return read

    def guard_digest(source, *args, **kwargs):
        global seconds
        is_input = (rank != 0 or rank_measurements) and Path(source.name).resolve() in input_paths
        if rank != 0 and is_input:
            raise AssertionError(f"rank {rank} hashed provenance input {source.name}")
        result = digest(source, *args, **kwargs)
        if rank_measurements and is_input:
            seconds += 2
        return result

    def takes(duration, action):
        def run(*args, **kwargs):
            global seconds
            result = action(*args, **kwargs)
            seconds += duration
            return result
        return run

    load_seconds = (2, 5)[rank] if rank_measurements else 2
    rss = nullcontext()
    if rank_measurements:
        bytes_per_unit = 1 if sys.platform == "darwin" else 1024
        value = (256 * 1024, 768 * 1024)[rank] // bytes_per_unit
        rss = patch.object(train, "resource", SimpleNamespace(
            RUSAGE_SELF=train.resource.RUSAGE_SELF, getrusage=lambda _: SimpleNamespace(ru_maxrss=value),
        ))
    with (rss, patch.object(train, "platform", SimpleNamespace(
              python_version=guard_environment(platform.python_version), machine=guard_environment(platform.machine),
          )),
          patch.object(train, "hashlib", SimpleNamespace(file_digest=guard_digest, sha256=hashlib.sha256)),
          patch.object(train, "time", SimpleNamespace(perf_counter=lambda: seconds)),
          patch.object(train, "read_replay_buffer", takes(load_seconds, train.read_replay_buffer)),
          patch.object(train, "accumulate_gradients", takes(3, train.accumulate_gradients)),
          patch.object(train, "diagnose", takes(5, train.diagnose)),
          patch.object(train, "export_onnx", takes(7, train.export_onnx))):
        raise SystemExit(main())
