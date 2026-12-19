"""Replay the winning alternatives and actual continuations with the engine's state command."""
from hashlib import sha256
import json
from pathlib import Path
import statistics
import subprocess
import sys


def verify(examples, engine, net):
    assert sha256(net.read_bytes()).hexdigest() == net.stem
    lines = ["usi", "setoption name USI_Hash value 1", "setoption name RuleSet value lishogi",
             f"setoption name EvalFile value {net}", "isready"]
    expected = []
    lengths = {}
    for e in examples:
        game_id = e["run"], e["pair"], e["game"]
        path = Path("data/matches", e["run"], "pairs", f'{e["pair"]:020}.json')
        p = json.loads(path.read_text())
        g = p["games"][e["game"]-1]
        i = e["hand"]-1
        actor = g["turns"][i]["side"]
        assert actor == g["termination"]["winner"]
        assert g["turns"][i]["response"]["usi"] == e["played"]
        assert len(g["turns"])-1-i == e["remaining"] > 0
        lengths.setdefault(game_id, e["remaining"])
        prefix = p["opening"]["moves"] + [t["response"]["usi"] for t in g["turns"][:i]]
        assert e["played"] not in e["choices"] and set(e["choices"].values()) == {"BareKing"}
        for mv in [e["played"], *e["choices"]]:
            lines.extend(["usinewgame", "position startpos moves "+" ".join(prefix + [mv]), "state"])
            expected.append("ongoing" if mv == e["played"] else f"win {actor} bare-king")
    lines.append("quit")
    result = subprocess.run([engine, "--protocol", "usi"], input="\n".join(lines)+"\n",
                            text=True, capture_output=True, check=True)
    assert not result.stderr and "error" not in result.stdout.lower()
    assert f"info string network_sha256 {net.stem}\n" in result.stdout
    statuses = [s.split(" status ")[1] for s in result.stdout.splitlines()
                if s.startswith("state rules L1,L2,P0,P3,R1,E1,E3 board ")]
    assert statuses == expected
    print("actual and alternatives",len(examples), len(expected)-len(examples))
    print("games and plies", len(lengths), sum(lengths.values()), statistics.median(lengths.values()),
          max(lengths.values()), max(lengths, key=lengths.get))


if __name__ == "__main__":
    data, engine, net = map(Path, sys.argv[1:])
    verify(json.loads(data.read_text())["examples"], engine, net)
