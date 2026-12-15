"""Check the decoded weights against direct feature sums on recorded human moves."""
from pathlib import Path
import json
import runpy
import sys

import numpy as np


def main(base, src, engine, positions, markers):
    check = runpy.run_path(str(base/"direct-screlu-evaluation/direct-screlu-evaluation-compatibility/compat.py"))
    static = runpy.run_path(str(base/"adhoc/direct-screlu-correction-by-piece/static.py"))
    lookup = runpy.run_path(str(base/"adhoc/direct-screlu-correction-and-piece-removal/source.py"))
    before,after = [lookup["sections"]((src/(name+".bin")).read_bytes()) for name in ("before","corrected")]
    weights = json.loads((src/"weights.json").read_bytes())
    games = [json.loads(line) for line in positions.read_bytes().splitlines()]
    lions = markers.read_text().splitlines()
    assert len(games) == len(lions) == 11273
    stages = np.array([r["stage"] for r in games])
    cmd = "".join(check["A"]["position_command"](r["moves"].split())+"eval\n" for r in games)
    mid = np.asarray(before["linear_midgame"],np.int64)
    end = np.asarray(before["linear_endgame"],np.int64)
    delta = np.asarray(after["linear_midgame"],np.int64) - mid
    scores = {}
    for key,spec in weights.items():
        assert spec["multiplier"] == int(key)/2
        new = mid + np.rint(spec["multiplier"] * delta).astype(np.int64)
        assert new.min() == spec["minimum"] and new.max() == spec["maximum"]
        linear = np.array([static["component"](check["A"]["pieces"],r,t,new,end,delta)[0]
                           for r,t in zip(games,lions,strict=True)])
        result = static["score"](engine,src/(spec["sha256"]+".bin"),cmd,check)
        assert np.array_equal(result["linear"],np.sign(linear)*(np.abs(linear)//720))
        scores[key] = result
    for key,values in scores.items():
        assert np.array_equal(values["nonlinear"],scores["2"]["nonlinear"])
        change = values["evaluation"] - scores["2"]["evaluation"]
        for stage in (40,100):
            differences = change[stages==stage]
            print(json.dumps(dict(multiplier=weights[key]["multiplier"],stage=stage,
                                  positions=len(differences),changed=int(np.count_nonzero(differences)),
                                  mean_absolute=float(np.abs(differences).mean()),
                                  max_absolute=int(np.abs(differences).max()))))


if __name__=="__main__":
    main(*map(Path,sys.argv[1:]))
