"""Capture deterministic ONNX and learning curves with the same input on each run."""

import hashlib
import json
import shutil
import sys
from pathlib import Path

sys.path.insert(0, str(Path.cwd()))
from tests.cli import init_arguments, require_success, run_cli, set_training_data, train_arguments
from tests.test_replay_buffer import cycle_files


def capture(destination: Path) -> None:
    root = destination.parent / "behavior-input"
    root.mkdir(exist_ok=True)
    initial = root / "initial"
    require_success(run_cli(init_arguments(initial, 29)))
    files = cycle_files(root)
    runs = {}
    for ranks in (1, 2):
        out = root / f"ranks-{ranks}"
        args = train_arguments(initial / "checkpoint.pt", out)
        set_training_data(args, [str(path) for path in files])
        latest = args.index("--latest-data") + 1
        args[latest:latest + 1] = [str(path) for path in files[1:]]
        args[args.index("--checkpoint-steps") + 1] = "2"
        require_success(run_cli(args, ranks))
        summary = json.loads((out / "summary.json").read_text())
        runs[ranks] = {"model_sha256": hashlib.sha256((out / "model.onnx").read_bytes()).hexdigest(),
                       "learning_curve": summary["learning_curve"], "config": summary["config"]}
    destination.write_text(json.dumps(runs, indent=2, sort_keys=True) + "\n")
    shutil.rmtree(root)


if __name__ == "__main__":
    capture(Path(sys.argv[1]).resolve())
