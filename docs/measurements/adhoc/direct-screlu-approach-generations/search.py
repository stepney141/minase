"""Re-evaluate the selected 8624 turns from an empty search state at each turn."""

import json
import runpy
import subprocess
import sys
from hashlib import sha256
from pathlib import Path

COMBINED = "9275575114332847564f57fbd2fe643dfe6b61b5"
PROGRAMS = {
    "f2eb705febe317229addc561ff8a0838c545e2eb": "73e8ad005b91494494beba5c2b56dd032890f8934f1ca5f149c7c22e8ae53a1d",
    "e057548780ba86738fd1c25bcd67ab24b49b7430": "7c96519496e3dcb0e87c269a28eed76d7557aac361a9f237085c9eae6373f24d",
    COMBINED: "ec9183f1bffe0bfc872e97caa071c3b171fd58c3be8916cdc26ea649f56e9c5d",
}


def experiments(app, legacy):
    digests = runpy.run_path(str(Path(__file__).with_name("values.py")))["DIGESTS"]
    for i in [2, 3]:
        gen = json.loads(
            Path(f"data/nnue-generation-iteration/gen-{i}/generation.json").read_bytes()
        )
        yield f"teacher{i}", legacy["ITERATION"], Path(gen["network_path"]), digests[i]
    for tag, run, which in app["cases"]:
        meta = json.loads(Path("data/matches", run, "manifest.json").read_bytes())[which]
        ((key, network),) = meta["options"]
        assert key == "EvalFile"
        yield tag, app["command"].parent.name, Path(network), meta["network_sha256"]
        if tag in ("gen3", "corrected"):
            yield tag + "260", COMBINED, Path(network), meta["network_sha256"]


def evaluate(legacy, api, rows, labels, spec, path):
    tag, commit, net, digest = spec
    assert net.stem == sha256(net.read_bytes()).hexdigest() == digest
    rule = legacy["HACHU_RULES"]
    cmd, setup = legacy["engine"](commit, rule, net)
    assert sha256(Path(cmd[0]).read_bytes()).hexdigest() == PROGRAMS[commit]
    assert legacy["TEACHER_NODES"] == 20000
    with subprocess.Popen(cmd, stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True) as p:
        try:
            api["send"](p, "usi", setup.strip(), "isready")
            info = api["read"](p, "readyok")
            assert "info string network_sha256 " + digest in info
            assert "option name USI_Hash type spin default 256 min 1 max 65536" in info
            assert "option name Threads type spin default 1 min 1 max 256" in info
            with path.open("x") as out:
                for n, (i, kind, v) in enumerate(labels):
                    api["send"](p, "usinewgame")
                    trial = api["query"](p, rows[i]["moves"], "nodes 20000")
                    assert trial["state"].startswith("state rules " + rule + " board ")
                    depth, unit, score, nodes, pv = trial["depths"][-1]
                    assert 1 <= nodes <= 20000 and depth >= 1
                    if tag == "teacher2":
                        assert (kind, v) == (unit, int(score)), (i, kind, v, unit, score)
                    print(json.dumps([i, unit, int(score), nodes, depth, pv.split()[0]]), file=out)
                    if (n + 1) % 100 == 0:
                        out.flush()
        finally:
            if p.poll() is None:
                api["send"](p, "quit")
            assert p.wait(timeout=20) == 0


def run(app_path, legacy_path, module, dest):
    app, legacy, api = [
        runpy.run_path(str(x)) for x in (app_path / "score.py", legacy_path, module)
    ]
    rows, labels = app["read"]()
    assert len(labels) == 8624
    for spec in experiments(app, legacy):
        name = spec[0]
        path = dest / (name + ".jsonl")
        print("start", name, flush=True)
        evaluate(legacy, api, rows, labels, spec, path)
        print(name, sha256(path.read_bytes()).hexdigest(), flush=True)


if __name__ == "__main__":
    run(*map(Path, sys.argv[1:]))
