"""Describe the relative scales on preselected self-play positions, without outcomes."""

import collections
import json
import statistics
import sys
from hashlib import sha256
from pathlib import Path


def slopes(source):
    raw = source.read_bytes()
    assert (
        sha256(raw).hexdigest()
        == "cb349ad8eebc6d0d5fc979d40623161600b750a4444be6fec6b40afb9311321d"
    )
    groups = collections.defaultdict(list)
    for item in map(json.loads, raw.splitlines()):
        run, _, _, mark = item["key"]
        v = item["values"]
        row = [v[k]["evaluation"] for k in ("u", "g", "j")]
        groups[run + "-" + mark].append(row)
        groups[mark].append(row)
    for key, series in sorted(groups.items()):
        u, g, j = zip(*series, strict=True)
        slopes = [statistics.linear_regression(u, other).slope for other in (g, j)]
        print(key, len(series), *slopes)


if __name__ == "__main__":
    assert __debug__
    slopes(Path(sys.argv[1]))
