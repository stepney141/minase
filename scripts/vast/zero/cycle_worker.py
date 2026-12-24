"""Run one Zero cycle with budgeted transfers through the existing runner."""
import argparse
from pathlib import Path
import subprocess
import sys

from . import zero_vast
from .rental import TransferJournal


def main():
    zero_dir = str(Path(__file__).resolve().parents[3] / "tools/train/zero")
    if zero_dir not in sys.path:
        sys.path.insert(0, zero_dir)
    from minase_zero.runner import Options, Remote, Runner, add_arguments

    parser = argparse.ArgumentParser()
    parser.add_argument("--transfer-journal", type=Path, required=True)
    add_arguments(parser)
    values = vars(parser.parse_args())
    journal = TransferJournal.load(values.pop("transfer_journal"))

    class BudgetedRemote(Remote):
        running_train = None

        def wait(self, stem, watch, known, seconds):
            state, names = super().wait(stem, watch, known, seconds)
            self.running_train = stem if Path(stem).name == "train" and state == "running" else None
            return state, names

        def exists(self, relative):
            if self.running_train is not None and relative == f"{self.running_train}/checkpoint.pt":
                return False
            return super().exists(relative)

        def _call(self, argv, timeout, input_text=None):
            if argv[0] == "rsync":
                return subprocess.run(argv, check=True, capture_output=True, text=True,
                                      timeout=timeout).stdout
            return super()._call(argv, timeout, input_text)

        def upload(self, root, files, timeout):
            journal.record("upload", sum(zero_vast._size(root / name) for name in files))
            super().upload(root, files, timeout)

        def download_many(self, files, target, timeout):
            journal.record("download", sum(size for _, size in self.digests(files, timeout).values()))
            super().download_many(files, target, timeout)

        def download(self, relative, target, timeout):
            journal.record("download", self.size(relative))
            super().download(relative, target, timeout)

    try:
        Runner(Options(**values), BudgetedRemote(None)).run()
    except zero_vast.TransferCapExceededError as error:
        print(error, file=sys.stderr)
        return 75
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
