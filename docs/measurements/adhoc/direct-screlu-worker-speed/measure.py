"""Counterbalance the worker counts, core assignments and networks across eight rounds."""
from collections import Counter
import json
import os
from pathlib import Path
import runpy
import sys
import time


def main(script, candidate, baseline, direct, gen3, out, depth):
    bench = runpy.run_path(script)["bench"]
    assert Path("/sys/bus/event_source/devices/cpu_core/cpus").read_text().strip() == "0-7"
    assert Path("/sys/bus/event_source/devices/cpu_atom/cpus").read_text().strip() == "8-19"
    settings = [
        ("D1P", direct, 1, [3]),
        ("D1E", direct, 1, [18]),
        ("D4P", direct, 4, list(range(2, 6))),
        ("D8P", direct, 8, list(range(8))),
        ("D12", direct, 12, list(range(17))),
        ("D12E", direct, 12, list(range(8, 20))),
        ("G1P", gen3, 1, [3]),
        ("G12", gen3, 12, list(range(17))),
    ]
    engines = {direct: candidate, gen3: baseline}
    assert len(engines)==2
    orders = [[(r+i) % 8 for i in (0, 1, 7, 2, 6, 3, 5, 4)] for r in range(8)]
    assert all(sorted(places) == list(range(8)) for places in zip(*orders, strict=True))
    transitions = Counter((a, b) for order in orders for a, b in zip(order, order[1:]))
    assert len(transitions) == 56 and max(transitions.values()) == 1
    signatures = {}
    with out.open("x") as f:
        for block, order in enumerate(orders):
            for j in order:
                label, net, threads, cores = settings[j]
                os.sched_setaffinity(0, cores)
                assert os.sched_getaffinity(0) == set(cores)
                t = time.time_ns()
                rows, (seconds, speed) = bench(engines[net], net, "lishogi", depth, threads)
                if threads == 1:
                    assert rows == signatures.setdefault(net, rows)
                total = sum(x[1] for x in rows.values())
                assert abs(speed * seconds - total) < seconds + speed * 1e-6
                print(json.dumps(dict(block=block, name=label, threads=threads, cores=cores,
                                      depth=depth, weight=net.stem, started=t, ended=time.time_ns(),
                                      positions=rows, nodes=total, elapsed=seconds, nps=speed)),
                      file=f, flush=True)
            print(block+1, flush=True)


if __name__ == "__main__":
    main(sys.argv[1], *map(Path, sys.argv[2:7]), int(sys.argv[7]))
