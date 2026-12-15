"""Load exact trajectories and pick one safe bishop move by the opponent's score."""

import json
import runpy
import subprocess
import sys
from contextlib import contextmanager
from hashlib import sha256
from pathlib import Path


def sample(source, design):
    raw = (source / "cases.jsonl").read_bytes()
    assert sha256(raw).hexdigest() == design["cases_sha256"]
    picked = []
    for line, choices in zip(
        raw.splitlines(), (source / "safe.jsonl").read_bytes().splitlines(), strict=True
    ):
        r = json.loads(line)
        if r["name"] not in design["source"] or r["side"] != 0 or r["kind"] != "b" or r["preset"]:
            continue
        if (
            r["actor"] != "VerticalMover"
            or r["loss"] <= r["prior_gain"] + r["reply_gain"]
            or not r["escape"]
        ):
            continue
        cases = json.loads(choices)
        assert r["escape"] == cases[0] and len(set(cases)) == len(cases)
        pair = json.loads(
            Path("data/matches", r["name"], "pairs", f"{r['pair']:020}.json").read_bytes()
        )
        game = pair["games"][r["game"] - 1]
        assert game["candidate_color"] == r["own"]
        moves = pair["opening"]["moves"] + [t["response"]["usi"] for t in game["turns"]]
        at = r["ply"] - 2
        assert moves[at : at + 3] == r["line"] and len(r["line"]) == 3
        src = str(r["file"]) + ("k" if r["own"] == "black" else "b")
        assert all(m.startswith(src) for m in cases) and not r["line"][0].startswith(src)
        picked.append(
            {
                "key": [r["name"], r["pair"], r["game"], r["ply"], r["tag"]],
                "rules": r["rules"],
                "cluster": [pair["opening"]["seed"], r["pair"]],
                "moves": moves[:at],
                "side": r["own"],
                "options": sorted(cases),
                "actual": r["line"][0],
                "capture": r["line"][1],
                "recaptured": r["recaptured"],
                "quiet": r["quiet"],
                "under_attack": r["attacked"],
            }
        )
    assert len(picked) == 117 and sum(r["recaptured"] for r in picked) == 114
    assert len({tuple(r["key"]) for r in picked}) == 117
    return picked


def config(base):
    design = json.loads((base / "design.json").read_bytes())
    spec = [
        json.loads(Path("data/matches", n, "manifest.json").read_bytes()) for n in design["source"]
    ]
    first = spec[0]["candidate"]
    for run in spec:
        for key in ("identity", "options", "network_sha256"):
            assert run["candidate"][key] == first[key]
    meta = first["identity"]
    assert meta["hash"] == design["engine"] and meta["args"] == []
    binary = Path("target/match-cache", meta["hash"], "minase")
    assert sha256(binary.read_bytes()).hexdigest() == meta["sha256"]
    ((option, net),) = first["options"]
    assert (
        option == "EvalFile"
        and first["network_sha256"] == design["net"] == sha256(Path(net).read_bytes()).hexdigest()
    )
    assert design["hash"] == 32
    return design, binary, net


@contextmanager
def engine(api, cfg, rules):
    design, binary, net = cfg
    with subprocess.Popen(
        [binary, "--protocol", "usi"], text=True, stdin=subprocess.PIPE, stdout=subprocess.PIPE
    ) as p:
        try:
            api["send"](
                p,
                "usi",
                "setoption name RuleSet value " + rules,
                "setoption name Threads value 1",
                "setoption name USI_Hash value 32",
                "setoption name EvalFile value " + net,
                "setoption name ResignValue value 99999",
                "isready",
            )
            assert "info string network_sha256 " + design["net"] in api["read"](p, "readyok")
            api["send"](p, "usinewgame")
            yield p
        finally:
            if p.poll() is None:
                api["send"](p, "quit")
            if p.wait(timeout=20):
                raise RuntimeError(p.returncode)


def score(api, cfg, r, mv, nodes):
    with engine(api, cfg, r["rules"]) as p:
        moves = r["moves"] + ([mv] if mv else [])
        api["send"](p, "position startpos moves " + " ".join(moves), "state")
        (state,) = api["read"](p, "state ")
        assert state.startswith("state rules " + r["rules"] + " board ")
        status = state.split(" status ")[1]
        if status != "ongoing":
            assert mv in r["options"]
            if status.startswith("win " + r["side"] + " "):
                return ["mate", "-0", 0, 0, []]
            assert status.startswith("draw ")
            return ["cp", "0", 0, 0, []]
        data = api["query"](p, moves, "nodes " + str(nodes))
        assert state == data["state"]
        depth, unit, v, count, pv = data["depths"][-1]
        assert 0 < count <= nodes and depth == len(data["depths"])
        return [unit, v, count, depth, pv.split()]


def rank(answer):
    unit, v = answer[:2]
    if unit == "mate":
        return (0, -int(v)) if v.startswith("-") else (2, -int(v))
    assert unit == "cp"
    return (1, int(v))


def choose(api, cfg, r):
    def search(mv, limit):
        return score(api, cfg, r, mv, limit)

    options = {mv: search(mv, 80000) for mv in r["options"]}
    pick = min(options, key=lambda mv: (rank(options[mv]), mv))
    deeper = {mv: search(mv, 320000) for mv in (pick, r["actual"])}
    return {
        "key": r["key"],
        "options": options,
        "pick": pick,
        "deeper": deeper,
        "parent": search(None, 1000000),
    }


def run(folder, source, module):
    api = runpy.run_path(str(module))
    cfg = config(folder)
    data = sample(source, cfg[0])
    target = folder / "choices"
    target.mkdir(exist_ok=True)
    for i, r in enumerate(data):
        dest = target / f"{i:04d}.json"
        if dest.is_file():
            stored = json.loads(dest.read_bytes())
            assert stored["key"] == r["key"] and sorted(stored["options"]) == r["options"]
            continue
        choice = choose(api, cfg, r)
        with dest.open("x") as f:
            json.dump(choice, f, separators=(",", ":"))
        print(i, flush=True)


if __name__ == "__main__":
    run(*map(Path, sys.argv[1:]))
