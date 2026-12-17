"""Extract the prespecified one-move repetition scores, with the full USI prefix."""

import json
import sys
from hashlib import sha256
from pathlib import Path

SERIES = {
    "d57": "direct-screlu-integrated-vs-v360-nodes20000",
    "d58": "direct-screlu-integrated-vs-v360-nodes80000",
}
EXPECTED = "f17b4c7465735216825f4f22225ea61bf190dc1e89fd9fcbffad99fe913d49b1"


def cases(matches):
    openings = {}
    for tag, name in SERIES.items():
        folder = matches / name
        cfg = json.loads((folder / "manifest.json").read_bytes())
        assert (
            cfg["canonical_rules"] == ["L1", "L2", "P0", "P3", "R1", "E1", "E3"]
            and not cfg["ponder"]
        )
        for n in range(1, 201):
            pair = json.loads((folder / "pairs" / f"{n:020}.json").read_bytes())
            assert pair["pair_number"] == n and len(pair["games"]) == 2
            opening = pair["opening"]["moves"]
            if tag == "d57":
                openings[n] = opening
            else:
                assert opening == openings[n]
            for leg, game in enumerate(pair["games"], 1):
                path = opening.copy()
                turns = game["turns"]
                for j, turn in enumerate(turns[:-1]):
                    response = turn["response"]
                    assert response["kind"] == "move"
                    ev = turn["evaluation"]
                    if ev and ev["score"] == {"kind": "cp", "value": 29742}:
                        assert ev["bound"] == "exact" and ev["perspective"] == turn["side"]
                        reply = turns[j + 1]["response"]
                        assert reply["kind"] == "move"
                        yield [tag, n, leg, j, response["usi"], reply["usi"], path.copy()]
                    path.append(response["usi"])
    assert len(set(map(tuple, openings.values()))) == 200


if __name__ == "__main__":
    rows = list(cases(Path(sys.argv[1])))
    assert len(rows) == 104 and len({tuple(r[:3]) for r in rows}) == 92
    assert len({r[1] for r in rows}) == 75
    output = "".join(json.dumps(row, separators=(",", ":")) + "\n" for row in rows)
    assert sha256(output.encode()).hexdigest() == EXPECTED
    sys.stdout.write(output)
