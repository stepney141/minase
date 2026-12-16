"""Re-evaluate competing worker moves from fresh child positions, always with one thread."""
from concurrent.futures import ThreadPoolExecutor
import json
from pathlib import Path
import runpy
import sys


def main(results, inputs, exe, gen3, corrected):
    report = runpy.run_path(Path(__file__).with_name("report.py"))
    audit = runpy.run_path(inputs)
    positions = {tuple(coords): moves for coords, moves in audit["cases"]()}
    moves = set()
    for row in report["load"](results):
        team = row["team"]
        options = {row["move"], team[0]["move"]}
        leader = report["most_common"](team)
        if leader is not None:
            options.add(leader)
        if len(options) > 1:
            for mv in options:
                moves.add((tuple(row["coords"]), mv))

    def evaluate(item):
        net, coords, mv, nodes = item
        errors, pv = audit["search"](exe, net, {}, positions[coords] + [mv],
                                     audit["NO_OVERRIDE"], f"nodes {nodes}")
        fields = pv[-2].split()
        if errors or fields[4] != "cp":
            raise ValueError((coords, mv, errors, pv[-2]))
        return dict(coords=coords, move=mv, net=net.stem, nodes=nodes,
                    depth=int(fields[2]), value=-int(fields[5]))

    tasks = [(net, coords, mv, nodes)
             for net in (Path(gen3), Path(corrected))
             for coords, mv in sorted(moves)
             for nodes in (1_600_000, 6_400_000)]
    with ThreadPoolExecutor(max_workers=6) as pool:
        for result in pool.map(evaluate, tasks):
            print(json.dumps(result), flush=True)


if __name__ == "__main__":
    main(*sys.argv[1:])
