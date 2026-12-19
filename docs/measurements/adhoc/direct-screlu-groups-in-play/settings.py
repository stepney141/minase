"""Identify each tuning option from the original comparison of four parameter groups."""

import json
import re
import runpy
import subprocess
import sys
from pathlib import Path


def settings(base):
    src = runpy.run_path(str(base / "direct-screlu-search-activation/activation.py"))
    bounds = runpy.run_path(str(base / "direct-screlu-parameter-groups/groups.py"))["GROUPS"]
    names = src["search_keys"]
    changed = src["overrides"]
    groups = [[(k, str(changed[k])) for k in names[lo:hi] if k in changed] for lo, hi in bounds]
    assert [len(g) for g in groups] == [27, 30, 23, 3]
    assert {k: v for group in groups for k, v in group} == {k: str(v) for k, v in changed.items()}
    return groups, src["current"]


def options(groups, mask):
    assert 0 <= mask < 16
    return [[f"Tune_{k}", v] for i, g in enumerate(groups) if (mask >> i) & 1 for k, v in g]


def declared(tuner):
    p = subprocess.run(
        [tuner, "--protocol", "usi"],
        input="usi\nquit\n",
        text=True,
        capture_output=True,
        check=True,
    )
    assert not p.stderr and "usiok" in p.stdout.splitlines()
    rows = re.findall(
        r"^option name Tune_(\w+) type spin default (-?\d+) min (-?\d+) max (-?\d+)$",
        p.stdout,
        re.MULTILINE,
    )
    assert len(rows) == 104
    return {k: tuple(map(int, fields)) for k, *fields in rows}


if __name__ == "__main__":
    assert __debug__
    root, exe, chosen = sys.argv[1:]
    groups, defaults = settings(Path(root))
    assert declared(exe) == defaults
    all_options = [options(groups, k) for k in range(16)]
    if chosen == "all":
        print(json.dumps(all_options))
    else:
        mask = int(chosen)
        assert 0 <= mask < 16
        for name, value in all_options[mask]:
            print("--candidate-option")
            print(f"{name}={value}")
