"""Retry each final defense with both engines, then play on from each six-ply escape."""

import json
import runpy
import subprocess
import sys
from contextlib import ExitStack, contextmanager
from hashlib import sha256
from pathlib import Path


@contextmanager
def open_engine(api, spec):
    identity = spec["identity"]
    assert identity["kind"] == "commit"
    exe = Path("target/match-cache", identity["hash"], "minase")
    assert sha256(exe.read_bytes()).hexdigest() == identity["sha256"]
    ((key, path),) = spec["options"]
    net = Path(path)
    assert key == "EvalFile" and net.stem == spec["network_sha256"]
    with subprocess.Popen(
        [exe, "--protocol", "usi"], text=True, stdin=subprocess.PIPE, stdout=subprocess.PIPE
    ) as p:
        try:
            api["setup"](p, net, 99999, 256)
            yield p
        finally:
            if p.poll() is None:
                api["send"](p, "quit")
            if p.wait(timeout=20):
                raise RuntimeError(p.returncode)


def play_on(api, players, history, limit, rules):
    trace = []
    while True:
        p = players[len(history) % 2]
        api["send"](p, "position startpos moves " + " ".join(history), "state")
        (state,) = api["read"](p, "state ")
        assert state.startswith("state rules " + rules + " board ")
        status = state.split(" status ")[1]
        if status != "ongoing" or len(history) == 4096:
            other = players[1 - len(history) % 2]
            api["send"](other, "position startpos moves " + " ".join(history), "state")
            assert api["read"](other, "state ") == [state]
            return dict(status=status, trace=trace)
        result = api["query"](p, history, f"nodes {limit}")
        move = result["best"]
        assert move != "resign" and 0 < result["depths"][-1][3] <= limit
        history.append(move)
        trace.append(move)


def run(module, folder):
    api = runpy.run_path(str(module))
    root = Path("data/matches", folder.name)
    spec = json.loads((root / "manifest.json").read_bytes())
    rules = ",".join(spec["canonical_rules"])
    assert spec["max_ply"] == 4096
    for line in (folder / "defense.jsonl").read_text().splitlines():
        row = json.loads(line)
        assert row["run"] == folder.name
        number, index, i = row["pair"], row["game"], row["hand"] - 1
        pair = json.loads((root / f"pairs/{number:020d}.json").read_bytes())
        game = pair["games"][index - 1]
        turn = game["turns"][i]
        side = turn["side"]
        assert side != game["termination"]["winner"]
        assert i in (len(game["turns"]) - 1, len(game["turns"]) - 2)
        actual = turn["response"]["usi"]
        assert actual not in row["avoid_two"]
        assert set(row["avoid_six"]) <= set(row["avoid_four"]) <= set(row["avoid_two"])
        meta = dict(run=folder.name, pair=number, game=index, hand=i + 1, side=side, actual=actual)
        history = pair["opening"]["moves"] + [t["response"]["usi"] for t in game["turns"][:i]]
        assert side == ("black" if len(history) % 2 == 0 else "white")
        colors = ["black", "white"]
        roles = ["candidate" if c == game["candidate_color"] else "baseline" for c in colors]
        for role in roles:
            for limit in (20000, 80000, 400000, 2000000):
                with open_engine(api, spec[role]) as p:
                    trial = api["query"](p, history, f"nodes {limit}")
                    assert trial["state"].startswith("state rules " + rules + " board ")
                    assert trial["best"] != "resign" and 0 < trial["depths"][-1][3] <= limit
                    saves = [trial["best"] in row["avoid_" + n] for n in ("two", "four", "six")]
                    print(
                        json.dumps(
                            dict(
                                **meta,
                                role=role,
                                limit=limit,
                                best=trial["best"],
                                info=trial["depths"][-1][:4],
                                saves=saves,
                            )
                        ),
                        flush=True,
                    )
        for move in row["avoid_six"]:
            for limit in (20000, 80000):
                with ExitStack() as stack:
                    engines = [stack.enter_context(open_engine(api, spec[r])) for r in roles]
                    play = play_on(api, engines, history + [move], limit, rules)
                    print(json.dumps(dict(**meta, move=move, limit=limit, **play)), flush=True)


if __name__ == "__main__":
    run(*map(Path, sys.argv[1:]))
