"""Keep correction coefficients and their fit settings separately from private game data."""
import json
from pathlib import Path
import sys

summary, path = map(Path, sys.argv[1:])
fit = json.loads(summary.read_bytes())
fields = ("seed", "taus", "selected_tau", "calibration", "tau_losses", "games", "positions",
          "kinds", "rank_coefficients", "file_coefficients")
with path.open("x") as stream:
    json.dump({k: fit[k] for k in fields}, stream, indent=2)
    stream.write("\n")
