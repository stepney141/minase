"""Compare the same material interval after checking the occupied cells."""

import json
import runpy
import sys
from pathlib import Path

api = runpy.run_path(str(Path(__file__).with_name("summary.py")))
check = api["check"]


def blocks(d, key):
    if key == "hachu":
        yield api["external"](d / "other-1.json")
    else:
        ref = check["read"](d / "all" / f"checked-{key}.json")
        for i in range(ref["files"]):
            yield check["rows"](d / "all" / key, i)


def restrict(d, key):
    parts = {"advantage": []}
    if key == "hachu":
        parts["higher"] = []
    else:
        parts["behind"] = []
    for rows in blocks(d, key):
        lead = rows["lead"]
        for name, acc in parts.items():
            sign = -1 if name == "behind" else 1
            margin = sign * lead
            chosen = (
                margin >= 4500
                if name == "higher"
                else (margin >= 3000) & (margin < 4500)
            )
            if chosen.any():
                acc.append(api["moments"](rows[chosen], sign))
    return {name: api["fits"](acc) for name, acc in parts.items()}


if __name__ == "__main__":
    assert __debug__
    result = {k: restrict(Path(sys.argv[1]), k) for k in ("1", "3", "hachu")}
    print(json.dumps(result, allow_nan=False))
