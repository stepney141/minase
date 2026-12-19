"""Score the 12,127 previously audited positions with one executable."""

import json
import re
import subprocess
import sys
from hashlib import sha256
from pathlib import Path

source = Path("data/audits/gen3-network-against-v2-6-0-2026-12-06")
command = Path("target/match-cache/e057548780ba86738fd1c25bcd67ab24b49b7430/minase")
cases = [
    ["gen3", "direct-screlu-evaluation-placement-corrected", "baseline"],
    ["v260", "direct-screlu-evaluation-placement-v260", "candidate"],
    ["base", "direct-screlu-uncorrected-vs-gen3", "candidate"],
    ["corrected", "direct-screlu-evaluation-placement-corrected", "candidate"],
]


def check(path, digest):
    raw = path.read_bytes()
    assert sha256(raw).hexdigest() == digest
    return json.loads(raw)


def read():
    positions = check(
        source / "positions.json",
        "a712acb3fadc5086c1e3d7aa677853188094c7037d8075a918297fba34ec8e72",
    )
    teacher = check(
        source / "teacher-like-values.json",
        "3ae25844763f4a2fdc754db2c0678c711f1962f732b983cd22ace814a33a24a8",
    )
    assert len(positions) == 12127 and len(teacher) == len(set(i for i, _, _ in teacher)) == 8624
    return positions, teacher


def score(target, prefix, run, side, pp):
    spec = json.loads(Path("data/matches", run, "manifest.json").read_bytes())[side]
    meta = spec["identity"]
    assert (
        command.parent.name == meta["hash"]
        and sha256(command.read_bytes()).hexdigest() == meta["sha256"]
    )
    ((option, net),) = spec["options"]
    assert (
        option == "EvalFile"
        and sha256(Path(net).read_bytes()).hexdigest() == spec["network_sha256"]
    )
    commands = [
        "usi",
        "setoption name RuleSet value L1,L3,P0,P5,P6,R2,E1,E2",
        "setoption name EvalFile value " + net,
        "isready",
    ]
    for p in pp:
        commands.extend(["position startpos moves " + " ".join(p["moves"]), "eval"])
    commands.append("quit")
    out = subprocess.run(
        [command, "--protocol", "usi"],
        input="\n".join(commands) + "\n",
        text=True,
        capture_output=True,
        check=True,
    )
    assert (
        not out.stderr
        and "info string error" not in out.stdout
        and "info string network_sha256 " + spec["network_sha256"] + "\n" in out.stdout
    )
    columns = (
        ["evaluation", "psqt", "dense", "fv-scale"]
        if prefix == "gen3"
        else ["evaluation", "linear", "nonlinear"]
    )
    values = {
        k: [
            int(x) for x in re.findall("^info string " + k + r" (-?\d+)$", out.stdout, re.MULTILINE)
        ]
        for k in columns
    }
    if not all(len(col) == len(pp) for col in values.values()):
        raise ValueError((out.stdout[:1400], {k: len(v) for k, v in values.items()}))
    for i, t in enumerate(values["evaluation"]):
        assert abs(t) < 28999
        if prefix == "gen3":
            assert values["fv-scale"][i] > 0
            assert int((values["psqt"][i] + values["dense"][i]) / values["fv-scale"][i]) == t
        else:
            assert values["linear"][i] + values["nonlinear"][i] == t
    if prefix in ("gen3", "v260"):
        path = "static-generation-3" if prefix == "gen3" else "static-v2.6.0"
        reference = json.loads((source / (path + ".json")).read_bytes())
        if values["evaluation"] != reference:
            raise ValueError(
                (prefix, sum(a != b for a, b in zip(values["evaluation"], reference, strict=True)))
            )
    with (target / (prefix + ".json")).open("x") as f:
        json.dump(values, f, separators=(",", ":"))
    print(prefix, len(pp), spec["network_sha256"], flush=True)


if __name__ == "__main__":
    dest = Path(sys.argv[1])
    pp, _ = read()
    for name, m, s in cases:
        score(dest, name, m, s, pp)
