"""保存済みの2手順を8種類の重みで採点する。各局面で探索を初期化する。"""

import json
import runpy
import subprocess
import sys
from hashlib import sha256
from pathlib import Path

BASE = Path(__file__).resolve().parents[1]
DATA = Path("data/strength-20261213/resume-20261214")
GAMES = DATA / "recipe-comparisons/stage-repeat/games"
SOURCE = runpy.run_path(str(BASE / "direct-screlu-path-ranking/score.py"))
API = runpy.run_path(str(BASE / "direct-screlu-resignation/replay.py"))
ARCHIVE = {
    "d0b": "de8a900ee71b0cc6b852686bbaf3f41455f21de25f0d7cd4eaa0449648ed12f9",
    "d2": "04ac73e6b14e1b72c49facaf1adf7897bae9dae0a7cb1d3356130c912645d067",
    "s1": "c6387d0c660d3e92210fd9afecc69cac1ec0d700d4a7e5f11e6912f6b68f5522",
    "s2": "a27df4995560db51fc1e4cdaf94ce0f79b04767b97f9540746c31fd1adf9f9b5",
}
NETS = {
    "h": ("horse", "546d2085eeadd7bf54f4e2d3dbe777cdbf6e77698ce3187377b17a2cf3f483c7"),
    "m": (
        "fit-correction/matches",
        "ad4be07073fe41ebbaf6b9911acf90426fc214b8a048af519c9e7f4d3226e15d",
    ),
    "g": ("fit-correction/matches", SOURCE["PLAN"]["networks"]["g"]),
    "u": ("recipe-comparisons", SOURCE["PLAN"]["networks"]["u"]),
}
COMPARISONS = [
    ("s1", "d0b"),
    ("s2", "d2"),
    ("d2", "d0b"),
    ("s2", "s1"),
    ("m", "h"),
    ("m", "g"),
    ("h", "u"),
    ("g", "u"),
]


def config(label):
    if label in ARCHIVE:
        binary = DATA / "october-play/build1" / label
        assert sha256(binary.read_bytes()).hexdigest() == ARCHIVE[label]
        return [binary, "--protocol", "usi", "--rules", "lishogi"], None
    binary = Path("target/match-cache/d934e642fca4ff6d1f3513c5bbc8cb0cf396ca24/minase")
    assert (
        sha256(binary.read_bytes()).hexdigest()
        == "f0664ae4d4e19d73e69891ea4587c011712532afaadb9c3b9343c2dc7275b285"
    )
    folder, digest = NETS[label]
    net = DATA / folder / (digest + ".bin")
    assert sha256(net.read_bytes()).hexdigest() == digest
    return [binary, "--protocol", "usi"], net.resolve()


def rate(command, net, position):
    send, read = API["send"], API["read"]
    with subprocess.Popen(
        command, stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True
    ) as p:
        try:
            send(p, "usi")
            if net is not None:
                send(
                    p,
                    "setoption name RuleSet value lishogi",
                    f"setoption name EvalFile value {net}",
                )
            send(
                p,
                "setoption name Threads value 1",
                "setoption name USI_Hash value 32",
                "setoption name ResignValue value 99999",
                "isready",
            )
            ready = read(p, "readyok")
            if net is not None:
                assert f"info string network_sha256 {net.stem}" in ready
            moves = position["moves"]
            send(
                p,
                "usinewgame",
                "position startpos moves " + " ".join(moves),
                "state",
                "eval",
            )
            state, *values = read(p, "info string end")
            assert state.startswith("state rules " + position["rules"] + " board ")
            assert state.endswith(
                (" b" if position["side"] == 0 else " w") + " status ongoing"
            )
            (value,) = [
                int(v.split()[-1])
                for v in values
                if v.startswith("info string evaluation ")
            ]
            search = SOURCE["score"](API, p, moves, 20000)
            return {"state": state, "static": value, "search": search}
        finally:
            if p.poll() is None:
                send(p, "quit")
            if p.wait(timeout=10):
                raise RuntimeError(p.returncode)


if __name__ == "__main__":
    if not __debug__:
        raise RuntimeError("Pythonの検査を有効にして実行すること")
    for name in sys.argv[2:]:
        command, net = config(name)
        with (Path(sys.argv[1]) / (name + ".jsonl")).open("x") as output:
            for item, row in SOURCE["endpoints"](GAMES):
                record = rate(command, net, row)
                result = {"idx": item["idx"], "path": item["network"], **record}
                print(json.dumps(result), file=output)
        print(name, flush=True)
