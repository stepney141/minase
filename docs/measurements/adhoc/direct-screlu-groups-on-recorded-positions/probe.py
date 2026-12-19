"""Attribute search depth and move changes to four disjoint sets of coefficients."""
from hashlib import sha256
import json
from pathlib import Path
import re
import runpy
import sys


def inputs(clock, corrected):
    for run, base, inc in (("direct-screlu-evaluation-corrected-stc", 10000, 100),
                           ("direct-screlu-evaluation-corrected-ltc", 60000, 200)):
        cases = list(clock["inputs"](run, corrected, base, inc))
        assert len(cases) == 32
        for r in cases:
            yield run, r


def measure(folder, tuner, old, new, corrected, gen3, first, count):
    assert sha256(tuner.read_bytes()).hexdigest() == "6ab70613af14b19616b0e7e33afb71d9fc096f1b0a2898dc9e7bcf16cdd2c7e7"
    source = runpy.run_path(str(folder/"direct-screlu-search-activation/activation.py"))
    clock = runpy.run_path(str(folder/"direct-screlu-recorded-clocks/at_clock.py"))
    replay = runpy.run_path(str(folder/"direct-screlu-resignation/replay.py"))
    ranges = runpy.run_path(str(folder/"direct-screlu-parameter-groups/groups.py"))["GROUPS"]
    keys, values = source["search_keys"], source["overrides"]
    groups = [{k: values[k] for k in keys[a:b] if k in values} for a, b in ranges]
    assert [len(x) for x in groups] == [27, 30, 23, 3]
    assert all(sha256(f.read_bytes()).hexdigest() == f.stem for f in (corrected, gen3))
    settings = []
    for mask in range(16):
        subset = {k: v for j, group in enumerate(groups) if mask & (1 << j)
                  for k, v in group.items()}
        settings.append(dict(current=source["current"], overrides=subset))
    assert settings[15]["overrides"] == values and not settings[0]["overrides"]
    assert 0 <= first < first + count <= 64
    for index, (run, r) in enumerate(inputs(clock, corrected)):
        if not first <= index < first+count:
            continue
        case = dict(r, clock="nodes 400000")
        for net in (corrected, gen3):
            trials = []
            for mask, params in enumerate(settings):
                s = clock["search"](tuner, net, case, bool(mask), params)
                assert s["stop"] == "nodes"
                rows = []
                for text in s["pv"]:
                    hit = re.fullmatch(r"info depth (\d+) score (cp|mate) ([+-]?\d+) nodes (\d+) pv (.*)", text)
                    d, unit, score, nodes, line = hit.groups()
                    rows.append([int(d), unit, score, int(nodes), line])
                assert rows[-1][3] <= 400000 and rows[-1][4].split()[0] == s["best"]
                trials.append(rows)
            references = []
            for m, engine in ((0, old), (15, new)):
                pos = r["position"].split()
                deep, = replay["search"](engine, net, [(pos, "nodes 6400000")], 99999)
                assert deep["state"].startswith("state rules L1,L2,P0,P3,R1,E1,E3 ")
                data = deep["depths"]
                assert data[:len(trials[m])] == trials[m] and data[-1][3] <= 6400000
                assert sum(x[3] <= 400000 for x in data) == len(trials[m])
                references.append(data[-1])
            print(json.dumps(dict(index=index, run=run, pair=r["pair"], game=r["game"],
                                  turn=r["own"], net=net.stem, rows=[x[-1] for x in trials],
                                  deep=references), separators=(",", ":")), flush=True)


if __name__ == "__main__":
    measure(*map(Path, sys.argv[1:7]), *map(int, sys.argv[7:]))
