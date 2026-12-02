"""Run the real training CLI and park rank zero after its first durable checkpoint."""

from pathlib import Path
import signal
import sys
from unittest.mock import patch

from minase_zero import train
from minase_zero.__main__ import main


if __name__ == "__main__":
    ready = Path(sys.argv.pop(1))
    save = train._save_checkpoint

    def save_and_park(path, state):
        save(path, state)
        if 0 < state["completed_steps"] < state["total_steps"]:
            ready.touch(exist_ok=False)
            while True:
                signal.pause()

    with patch.object(train, "_save_checkpoint", side_effect=save_and_park):
        raise SystemExit(main())
