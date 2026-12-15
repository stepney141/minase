"""Reheader the four archived P files and compare both evaluators on identical positions."""

import json
import runpy
import struct
import sys
from hashlib import sha256
from pathlib import Path

GEN3 = "415020879b9086772acb168397dfa406a1432350c151f87b635b3f271153d1a9"
COMMIT = "e057548780ba86738fd1c25bcd67ab24b49b7430"
EXE = "7c96519496e3dcb0e87c269a28eed76d7557aac361a9f237085c9eae6373f24d"


def rename(old, known):
    version, total, size = struct.unpack_from("<III", old)
    assert version == 0x7AF32F21 and total == 0xB63F62C1
    assert (size, old[12:22]) in {(193, b"Features=P"), (194, b"Features=P")}
    assert old[12 + size : 20 + size] == bytes.fromhex("010000008f130cd5")
    updated = bytearray(old)
    updated[4:8] = known[4:8]
    updated[21] = ord("A")
    updated[16 + size : 20 + size] = known[16 + 194 : 20 + 194]
    assert sum(a != b for a, b in zip(old, updated, strict=True)) == 9
    return bytes(updated)


def prepare(folder, values, known):
    sample = known.read_bytes()
    assert sha256(sample).hexdigest() == known.stem == GEN3
    for i, digest in enumerate(values["DIGESTS"]):
        path = folder / (digest + ".bin")
        old = path.read_bytes()
        assert sha256(old).hexdigest() == digest
        updated = rename(old, sample)
        key = sha256(updated).hexdigest()
        if i == 3:
            assert updated == sample
        else:
            with (folder / (key + ".bin")).open("xb") as f:
                f.write(updated)
        print(i, key, flush=True)


def verify(folder, values, app, ref, policy):
    command = Path(f"target/match-cache/{COMMIT}/minase")
    assert sha256(command.read_bytes()).hexdigest() == EXE
    rows, _ = runpy.run_path(str(app / "score.py"))["read"]()
    assert len(rows) == 12127
    networks = json.loads(policy.read_bytes())["converted_sha256"]
    assert len(networks) == 4 and networks[-1] == GEN3
    for i, key in enumerate(networks):
        network = folder / (key + ".bin")
        assert sha256(network.read_bytes()).hexdigest() == key
        data = values["collect"](command, network, rows, 1 if i == 0 else 11)
        assert data == json.loads((ref / f"gen{i}.json").read_bytes())
        print(i, len(rows), len(data), key, flush=True)


if __name__ == "__main__":
    mode, folder, values, *rest = sys.argv[1:]
    {"prepare": prepare, "verify": verify}[mode](
        Path(folder), runpy.run_path(values), *map(Path, rest)
    )
