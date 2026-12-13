"""Check static scores and bench output, then fit the same models as the December 6 audit."""
from hashlib import sha256
import json
from pathlib import Path
import runpy
import subprocess
import sys

import numpy as np

AUDIT = "gen3-network-against-v2-6-0-2026-12-06"
A = runpy.run_path(f"docs/audits/{AUDIT}/analyze.py")
DATA = Path("data/audits") / AUDIT
CACHE = Path("target/match-cache")
OLD = CACHE / "f4f03a344d6811dc07ab7960f8bb1f944767b31b/minase"
NETS = Path("/mnt/synology_nas/minase/nnue/nets")
GEN3 = NETS / "415020879b9086772acb168397dfa406a1432350c151f87b635b3f271153d1a9.bin"
SIMPLE = NETS / "d0d1bf33fa7aef3faa40fb0696872eb632a959313d9b03a6df216d99b4f5441d.bin"
LEGACY = {
    "corrected": (Path("data/nnue-outcome-regression/minase-corrected"),
                  "3a5dfa9ee988afea4f3c2bcbdc3e6533b6f0f6863c9a9d70f6899783878eeb06",
                  "d7a1edb63e8acab062eb24cc52fb137a610ffc8a94243c7a75f42c89e13f5451.bin"),
    "v260": (CACHE / "bac8e2c9367107d47d8cb3c71ae6757044d0ddc8/minase",
             "40eadf13b1a211f53731984b47ae3111deda05ccdb6461f2be83b3c067db197c",
             "2a5925b289d966f57d7e85e2cc779d8c2d03fbc702eaaff33c7ece538442b27b.bin"),
}


def run(engine, net, rules, commands, hash_mb):
    args = [engine, "--protocol", "usi"]
    lines = ["usi", f"setoption name USI_Hash value {hash_mb}"]
    if net is None:
        args += ["--rules", rules]
    else:
        lines += [f"setoption name RuleSet value {rules}", f"setoption name EvalFile value {net}"]
    script = "\n".join([*lines, "isready", commands, "quit", ""])
    proc = subprocess.run(args, input=script, text=True, capture_output=True, check=True)
    output = proc.stdout.splitlines()
    errors = [s for s in output if "error" in s.lower()]
    if errors or proc.stderr or "readyok" not in output:
        raise ValueError((engine, errors[:2], proc.stderr))
    if net and f"info string network_sha256 {net.stem}" not in output:
        raise ValueError(f"network identity mismatch: {net}")
    return output


def bench(engine, net):
    out = run(engine, net, "lishogi", "bench depth 12", 256)
    rows = [s.partition(" elapsed=")[0] for s in out if s.startswith("info string position=")]
    if len(rows) != 15:
        raise ValueError((net, len(rows)))
    return rows


def values(engine, net, positions):
    script = "".join(A["position_command"](p["moves"]) + "eval\n" for p in positions)
    out = run(engine, net, A["HACHU_RULES"], script, 1)
    fields = {}
    for field in ("evaluation", "linear", "nonlinear"):
        fields[field] = np.array([int(s.split()[3]) for s in out
                                  if s.startswith(f"info string {field} ")])
    score = fields["evaluation"]
    if len(score) != len(positions):
        raise ValueError((net, len(score)))
    if net is not None and net != GEN3:
        if len(fields["linear"]) != len(score) or len(fields["nonlinear"]) != len(score):
            raise ValueError(f"incomplete breakdown: {net}")
        if not np.array_equal(score, np.clip(fields["linear"] + fields["nonlinear"], -28999, 28999)):
            raise ValueError(f"breakdown mismatch: {net}")
    return fields


def compare(engine, directory):
    positions = json.loads((DATA / "positions.json").read_text())
    if len(positions) != 12127:
        raise ValueError(len(positions))
    scores = {}
    for name, (original, digest, net) in LEGACY.items():
        if sha256(original.read_bytes()).hexdigest() != digest:
            raise ValueError(original)
        before = values(original, None, positions)
        after = values(engine, directory / net, positions)
        checks = ["evaluation", "nonlinear"]
        if len(before["nonlinear"]) != len(positions):
            raise ValueError(f"incomplete breakdown: {original}")
        for field in checks:
            mismatches = np.flatnonzero(before[field] != after[field])
            if mismatches.size:
                i = mismatches[0]
                raise ValueError((name, field, i, before[field][i], after[field][i]))
        scores[name] = after["evaluation"]
        print(name, "matched", len(positions), checks, file=sys.stderr)
    for net in (GEN3, SIMPLE):
        old, new = bench(OLD, net), bench(engine, net)
        if old != new:
            raise ValueError((net, [(a,b) for a,b in zip(old, new) if a!=b][:1]))
        nodes = sum(int(row.split("nodes=")[1].split()[0]) for row in new)
        print(net.stem, "bench", len(new), "nodes", nodes, file=sys.stderr)
    scores["generation 3"] = values(engine, GEN3, positions)["evaluation"]
    for name, file in [("generation 3", "static-generation-3.json"), ("v260", "static-v2.6.0.json")]:
        if not np.array_equal(scores[name], json.loads((DATA / file).read_text())):
            raise ValueError((file, "inconsistent with December audit"))
    labels = json.loads((DATA / "teacher-like-values.json").read_text())
    samples = [(i, value) for i, kind, value in labels if kind == "cp"]
    if len(labels) != 8624 or len(samples) != 8359 or len({i for i, _ in samples}) != len(samples):
        raise ValueError("unexpected reference sample")
    indices, target = map(np.array, zip(*samples))
    lead = np.array([positions[i]["lead"] for i in indices])
    report = {}
    for band, keep in {"all": lambda v: np.ones(v.shape, dtype=bool), **A["BANDS"]}.items():
        select = keep(lead)
        actual, ref = indices[select], target[select]
        rows = [positions[i] for i in actual]
        group = {"count": len(rows), "reference": A["fit"](rows, ref)}
        for name, values_ in scores.items():
            x = values_[actual]
            group[name] = dict(A["fit"](rows, x), mae=float(np.abs(x - ref).mean()),
                               correlation=float(np.corrcoef(x, ref)[0, 1]))
        report[band] = group
    print(json.dumps(report, allow_nan=False, indent=2))


if __name__ == "__main__":
    compare(Path(sys.argv[1]), Path(sys.argv[2]))
