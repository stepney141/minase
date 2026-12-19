"""Count inline stacks of the quiet-move order key on an existing search profile."""
from contextlib import redirect_stdout
import io
from pathlib import Path
import re
import runpy
import subprocess
import sys


def totals(script, binary, data):
    sys.argv = [script, data, binary, "--raw", "--top", "1"]
    with redirect_stdout(io.StringIO()):
        samples = runpy.run_path(script)
    if (not samples["offset"] or not samples["keys"] or samples["proc"].returncode
            or samples["res"].returncode or len(samples["keys"]) != len(samples["stacks"])):
        raise ValueError("incomplete address resolution")
    users = samples["allusers"]
    lines = subprocess.check_output(["perf", "script", "-i", data, "--hide-call-graph",
                                     "--no-inline", "-F", "tid"], text=True).split()
    if not users or len(users) != len(lines):
        raise ValueError("lost samples")
    entry = re.compile("::(search_iteration|search_root|negamax|quiesce)$")
    picker = re.compile("MovePicker.*::next$")
    sorting = re.compile("::sort|::select_nth|::partition|::introselect")
    key = "Reverse<i64>, core::cmp::Reverse<i64>, usize"
    searches = [u for u in users if any(entry.search(f) for f in u)]
    picks = [u for u in searches if any(picker.search(f) for f in u)]
    ordered = [u for u in picks if any(key in f and sorting.search(f) for f in u)]
    if not ordered or len(searches) * 2 < len(users):
        raise ValueError("check binary and function names")
    copied = sum(any("copy_nonoverlapping" in f for f in u) for u in ordered)
    print(Path(data).name, len(searches), len(picks), len(ordered), copied,
          f"{len(ordered) / len(searches):.2%}")


if __name__ == "__main__":
    source, engine, *paths = sys.argv[1:]
    for path in paths:
        totals(source, engine, path)
