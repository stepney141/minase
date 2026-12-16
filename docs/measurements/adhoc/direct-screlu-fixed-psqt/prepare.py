"""Combine frozen network identities and reference matches for the same opening check."""

import json
import sys
from hashlib import sha256
from pathlib import Path


def main(d, archive, output):
    plan = json.loads((d / "policy.json").read_bytes())
    raw = (archive / "combined.json").read_bytes()
    assert sha256(raw).hexdigest() == plan["archive"]
    old = json.loads(raw)
    for name in ("runner", "seed", "commit", "nodes", "threads", "hash_mb", "openings"):
        assert old[name] == plan[name]
    known = {k: old["converted_sha256"][k] for k in "cugj"}
    info = json.loads((output / "networks.json").read_bytes())
    assert info.keys() == plan["doses"].keys()
    for label, spec in info.items():
        assert [spec[k] for k in ("source", "num", "den")] == plan["doses"][label]
        known[label] = spec["sha256"]
    assert len(set(known.values())) == 7
    for k, digest in known.items():
        folder = output if k in info else archive
        assert sha256((folder / (digest + ".bin")).read_bytes()).hexdigest() == digest
    for tag in plan["back"].values():
        a, b = old["labels"][tag]
        assert a == "c" and b in "ugj"
        plan["labels"][tag] = [a, b]
        plan["folders"][tag] = old["folders"][tag]
    for new, base in plan["back"].items():
        a, b = plan["labels"][new]
        assert a == "c" and [a, info[b]["source"]] == plan["labels"][base]
    plan["converted_sha256"] = known
    plan["existing"] = "gc3"
    plan["sensitivity"] = {"different_search": []}
    plan["comparisons"] = [f"{base}-{new}" for new, base in plan["back"].items()]
    print(json.dumps(plan, indent=2))


if __name__ == "__main__":
    assert __debug__
    main(*map(Path, sys.argv[1:]))
