"""Re-export two older direct networks, then verify historical eval scores on all boards."""

import json
import re
import runpy
import subprocess
import sys
from hashlib import sha256
from pathlib import Path

import numpy as np


def main(out, source, compatibility, control, scores, cached):
    source["metadata"]()
    positions, _ = scores["read"]()
    binary = scores["command"]
    assert (
        sha256(binary.read_bytes()).hexdigest()
        == "7c96519496e3dcb0e87c269a28eed76d7557aac361a9f237085c9eae6373f24d"
    )
    historical = {
        line.split()[1]: line.split()[0]
        for line in (control / "targets.sha256").read_text().splitlines()
    }
    converted = {}
    for key, name in [("v", "raw"), ("h", "fixed"), ("p", "d0b")]:
        path = source["binary"](source["NETS"][name])
        raw = path.read_bytes()
        assert sha256(raw).hexdigest() == historical[str(path)]
        payload = compatibility["convert"](raw)
        digest = sha256(payload).hexdigest()
        dest = out / (digest + ".bin")
        if key == "v":
            assert digest == "2a5925b289d966f57d7e85e2cc779d8c2d03fbc702eaaff33c7ece538442b27b"
        with dest.open("xb") as stream:
            stream.write(payload)
        with np.load(cached / (name + ".npz")) as data:
            expected = data["integer"].tolist()
        assert len(expected) == len(positions) == 12127
        for n in range(0, len(positions), 512):
            commands = [
                "usi",
                "setoption name Threads value 1",
                "setoption name USI_Hash value 8",
                "setoption name RuleSet value L1,L3,P0,P5,P6,R2,E1,E2",
                "setoption name EvalFile value " + str(dest.resolve()),
                "isready",
            ]
            for sample in positions[n : n + 512]:
                commands.extend(["position startpos moves " + " ".join(sample["moves"]), "eval"])
            commands.append("quit")
            run = subprocess.run(
                [binary, "--protocol", "usi"],
                input="\n".join(commands) + "\n",
                text=True,
                capture_output=True,
                check=True,
            )
            assert not run.stderr and "info string error" not in run.stdout
            assert "info string network_sha256 " + digest + "\n" in run.stdout
            actual = [
                int(x) for x in re.findall("^info string evaluation (-?[0-9]+)$", run.stdout, re.M)
            ]
            assert actual == expected[n : n + 512], (
                key,
                n,
                len(actual),
                actual[:8],
                expected[n : n + 8],
            )
        converted[key] = {
            "source": str(path),
            "sha256": digest,
            "raw_sha256": historical[str(path)],
            "checked": len(expected),
        }
    print(json.dumps(converted, indent=2, sort_keys=True))


if __name__ == "__main__":
    d, src, compat, app, cache = map(Path, sys.argv[1:])
    main(
        d,
        runpy.run_path(str(src / "targets.py")),
        runpy.run_path(str(compat)),
        src,
        runpy.run_path(str(app / "score.py")),
        cache,
    )
