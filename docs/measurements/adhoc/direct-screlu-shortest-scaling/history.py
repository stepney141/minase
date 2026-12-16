"""Compare normal searches with histories carried over on each side of six recorded games."""

import json
import runpy
import sys
from hashlib import sha256
from pathlib import Path


def commands(opening, game, side):
    history = opening["moves"].copy()
    turns = []
    for t in game["turns"]:
        assert t["side"] == ("black", "white")[len(history) % 2]
        if t["side"] == side:
            turns.append((history.copy(), "nodes 20000"))
        history.append(t["response"]["usi"])
    return turns


def replay(api, path, engines, net, rules):
    config = json.loads((path / "manifest.json").read_bytes())
    assert config["rules_source"] == rules
    pair = json.loads((path / "pairs" / "00000000000000000001.json").read_bytes())
    assert pair["pair_number"] == 1 and pair["category"] is not None
    assert len(pair["games"]) == 2
    for number, game in enumerate(pair["games"], 1):
        count = 0
        for side in ("black", "white"):
            inputs = commands(pair["opening"], game, side)
            before, after = [api["search"](exe, net, inputs, 99999) for exe in engines]
            for (moves, _), old, new in zip(inputs, before, after, strict=True):
                assert old == new, (path.name, number, side, len(moves), old, new)
                assert 0 < old["depths"][-1][3] <= 20000
                count += 1
            digest = sha256(json.dumps(before, sort_keys=True).encode()).hexdigest()
            print(path.name, number, side, len(inputs), digest, flush=True)
        assert count == len(game["turns"])


def main(base, jcsa, before, after, net):
    assert __debug__ and before != after and sha256(net.read_bytes()).hexdigest() == net.stem
    for rules, source, tag in (
        ("lishogi", base / "direct-screlu-resignation", "stc"),
        ("lishogi", base / "direct-screlu-resignation", "ltc"),
        ("JCSA", jcsa, "jcsa-stc"),
    ):
        api = runpy.run_path(str(source / "replay.py"))
        path = Path("data/matches") / ("direct-screlu-combined-vs-v350-" + tag)
        replay(api, path, [before, after], net, rules)


if __name__ == "__main__":
    main(*map(Path, sys.argv[1:]))
