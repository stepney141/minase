"""Change only the divisor of the trained Generation 3 network and verify every score."""

import json
import runpy
import sys
from hashlib import sha256
from pathlib import Path


def measure(archive, app, gen, fixed, divisor):
    sources = json.loads((archive / "weights.json").read_bytes())
    old = sources["g"]
    assert old["output_divisor"] == 11
    original = (archive / (old["sha256"] + ".bin")).read_bytes()
    assert sha256(original).hexdigest() == old["sha256"]
    end = 12 + int.from_bytes(original[8:12], "little")
    name = original[12:end]
    assert name.endswith(b",fv_scale=11")
    altered = name.removesuffix(b"11") + str(divisor).encode("ascii")
    payload = original[:8] + len(altered).to_bytes(4, "little") + altered + original[end:]
    digest = sha256(payload).hexdigest()
    network = archive / (digest + ".bin")
    with network.open("xb") as out:
        out.write(payload)
    saved = network.read_bytes()
    assert saved[12 + int.from_bytes(saved[8:12], "little") :] == original[end:]
    assert sha256(saved).hexdigest() == digest

    app = runpy.run_path(str(app / "score.py"))
    command = app["command"]
    assert (
        sha256(command.read_bytes()).hexdigest()
        == "7c96519496e3dcb0e87c269a28eed76d7557aac361a9f237085c9eae6373f24d"
    )
    rows, _ = app["read"]()
    data = (fixed / "gen3.json").read_bytes()
    assert (
        sha256(data).hexdigest()
        == "553df078fa0dedd16dd63ebed177c1886934128ba216ab386eae7a8bf8b99a3c"
    )
    base = json.loads(data)
    assert set(base["fv-scale"]) == {11}
    collect = runpy.run_path(str(gen / "values.py"))["collect"]
    evaluations = []
    for start in range(0, len(rows), 512):
        sample = slice(start, start + 512)
        current = collect(command, network, rows[sample], divisor)
        for part in ("psqt", "dense"):
            assert current[part] == base[part][sample]
        evaluations.extend(current["evaluation"])
    assert len(rows) == len(evaluations) == 12127
    for a, b, u, v in zip(
        base["psqt"], base["dense"], base["evaluation"], evaluations, strict=True
    ):
        total = a + b
        sign = 1 if total >= 0 else -1
        assert (u, v) == (sign * (abs(total) // 11), sign * (abs(total) // divisor))
    result = {
        "original_sha256": old["sha256"],
        "sha256": digest,
        "tensors_sha256": sha256(original[end:]).hexdigest(),
        "checked": len(evaluations),
        "truncated": sum(
            (a + b) % divisor != 0 for a, b in zip(base["psqt"], base["dense"], strict=True)
        ),
        "original_truncated": sum(
            (a + b) % 11 != 0 for a, b in zip(base["psqt"], base["dense"], strict=True)
        ),
        "minimum": min(evaluations),
        "maximum": max(evaluations),
        "clipped": sum(abs(v) >= 28999 for v in evaluations),
    }
    return result


if __name__ == "__main__":
    inputs = list(map(Path, sys.argv[1:]))
    result = {"g" + str(d): measure(*inputs, d) for d in (8, 9)}
    print(json.dumps(result, sort_keys=True, indent=2))
