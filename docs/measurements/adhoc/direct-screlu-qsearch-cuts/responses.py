"""Cross-check every root disagreement at the extended depth with fresh searches."""
import json
from pathlib import Path
import runpy
import sys


def main(clean, gen3, corrected, inputs):
    here = Path(__file__).resolve().parent
    audit = runpy.run_path(here / "audit.py")
    options = runpy.run_path(here.parent / "direct-screlu-search-activation/activation.py")
    modes = [("gen3", gen3, {}), ("direct", corrected, {}),
             ("trial", corrected, options["overrides"])]
    cases = list(audit["cases"]())
    seen = set()
    reports = {}
    with open(inputs) as file:
        for line in file:
            entry = json.loads(line)
            index, source = entry["index"], entry["mode"]
            if cases[index] != (entry["coords"], entry["moves"]) or (index, source) in seen:
                raise ValueError((index, source))
            seen.add((index, source))
            for trial in entry["checks"]:
                if "deeper" not in trial:
                    continue
                a, b = trial["deeper"]
                if a == b:
                    continue
                for name, net, params in modes:
                    for mv in (None, a, b):
                        key = (index, name, mv)
                        if key in reports:
                            continue
                        moves = entry["moves"] + ([] if mv is None else [mv])
                        errors, lines = audit["search"](
                            clean, Path(net), params, moves, audit["NO_OVERRIDE"], "nodes 1600000"
                        )
                        if errors or lines[-2].split()[4] != "cp":
                            raise ValueError((errors, lines[-2]))
                        reports[key] = lines[-2:]
                    root = reports[index, name, None][1].split()[1]
                    scores = [-int(reports[index, name, mv][0].split()[5]) for mv in (a, b)]
                    print(json.dumps(dict(index=index, source=source, id=trial["id"], mode=name,
                                          a=a, b=b, root=root, scores=scores,
                                          difference=scores[1] - scores[0])), flush=True)
    if seen != {(i, m) for i in range(len(cases)) for m, _, _ in modes}:
        raise ValueError("incomplete inputs")


if __name__ == "__main__":
    main(*sys.argv[1:])
