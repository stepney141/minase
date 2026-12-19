"""Replay openings with a single fixed change to the final output bias."""

import json
import re
import runpy
import struct
import subprocess
import sys
from hashlib import sha256
from pathlib import Path

HERE = Path(__file__).resolve().parent


def read(path):
    return json.loads(path.read_bytes())


def shifted(plan, loss, original):
    assert sha256(loss.read_bytes()).hexdigest() == plan["inputs"]["loss"]
    result = read(loss)
    assert result["weights"]["G"] == plan["inputs"]["G"]
    shift = round(result["networks"]["G"]["bias"])
    data = bytearray(original.read_bytes())
    assert sha256(data).hexdigest() == result["weights"]["G"]
    assert shift == 11 and b"fv_scale=11" in data[:206]
    (bias,) = struct.unpack_from("<i", data, -36)
    assert bias == 224
    struct.pack_into("<i", data, -36, bias - shift * 11)
    return data


def inspect(api, proc, moves):
    api["send"](proc, "position startpos moves " + " ".join(moves), "eval")
    lines = api["read"](proc, "info string end")
    assert "info string structure LayerStack" in lines
    fields = {}
    for line in lines:
        hit = re.fullmatch(
            r"info string (evaluation|dense|psqt|fv-scale) (-?\d+)", line
        )
        if hit:
            assert hit[1] not in fields
            fields[hit[1]] = int(hit[2])
    assert fields["fv-scale"] == 11
    assert fields["evaluation"] == int((fields["dense"] + fields["psqt"]) / 11)
    return fields


def search(api, exe, net, plan, roots, check):
    data = []
    with subprocess.Popen(
        [exe, "--protocol", "usi"],
        text=True,
        stdin=subprocess.PIPE,
        stdout=subprocess.PIPE,
    ) as proc:
        try:
            api["setup"](proc, net, 99999, plan["hash"])
            for i, moves, recorded, _ in roots:
                row = {
                    "pair": i,
                    "side": len(moves) % 2,
                    "static": inspect(api, proc, moves),
                }
                previous = []
                for limit in plan["nodes"]:
                    api["send"](proc, "usinewgame")
                    reply = api["query"](proc, moves, f"nodes {limit}")
                    depths = [
                        [pv.split()[0], d, unit, int(value), nodes]
                        for d, unit, value, nodes, pv in reply["depths"]
                    ]
                    assert (
                        reply["best"] == depths[-1][0] and 1 <= depths[-1][-1] <= limit
                    )
                    if not previous and check:
                        assert depths[-1][:4] == recorded
                    assert previous == depths[: len(previous)]
                    previous = depths
                    row[str(limit)] = depths[-1]
                data.append(row)
                if i % 25 == 0:
                    print(net.stem[:10], i, file=sys.stderr, flush=True)
        finally:
            if proc.poll() is None:
                api["send"](proc, "quit")
            if proc.wait(timeout=20):
                raise RuntimeError(proc.returncode)
    return data


def measure(base, source, destination):
    plan = read(HERE / "offset.json")
    effort = base / "direct-screlu-opening-effort"
    api = runpy.run_path(str(base / "direct-screlu-resignation/replay.py"))
    ref = read(base / "direct-screlu-clock-and-nodes/study.json")
    assert ref["networks"]["G"] == plan["inputs"]["G"]
    exe = Path("target/match-cache", ref["commit"], "minase")
    assert sha256(exe.read_bytes()).hexdigest() == plan["inputs"]["engine"]
    raw = source / (ref["networks"]["G"] + ".bin")
    payload = shifted(plan, base / "direct-screlu-gen3-validation/loss.json", raw)
    dest = destination / (sha256(payload).hexdigest() + ".bin")
    with dest.open("xb") as output:
        output.write(payload)
    roots = list(
        runpy.run_path(str(effort / "measure.py"))["roots"](
            read(effort / "policy.json"), ref, "G"
        )
    )
    assert len(roots) == 200
    before = search(api, exe, raw, plan, roots, True)
    after = search(api, exe, dest, plan, roots, False)
    for a, b in zip(before, after, strict=True):
        x, y = a["static"], b["static"]
        assert x["psqt"] == y["psqt"] and x["dense"] - y["dense"] == 121
        assert x["evaluation"] - y["evaluation"] in (10, 11)
    return {"network": dest.stem, "before": before, "after": after}


if __name__ == "__main__":
    assert __debug__ and len(sys.argv) == 4
    result = measure(*(Path(x) for x in sys.argv[1:]))
    print(json.dumps(result, separators=(",", ":"), allow_nan=False))
