"""Link consecutive capture records, then measure the material swing once."""

import json
import runpy
import sys
from collections import Counter
from pathlib import Path


def summarize(data, role, price):
    rows = {(d["pair"], d["game"], d["ply"]): d for d in data}
    assert len(rows) == len(data)
    all_rook = []
    triple = []
    for (i, j, k), d in rows.items():
        if d["category"] != "R+H" or d["role"] != role:
            continue
        all_rook.append(d)
        if (i, j, k + 1) not in rows:
            continue
        e = rows[i, j, k + 1]
        if e["category"] != "BR" or not e["prev"]:
            continue
        assert e["role"] != role and d["recapture"] and e["prev_took"] == ["+H"]
        assert d["sequence"][1:4] == e["sequence"][:3]
        if (
            d["newly_promoted"]
            and d["prev_took"] == ["P"]
            and e["piece"] == "B"
            and e["sequence"][2].endswith("+")
        ):
            net = (
                price("H", False)
                - price("R", False)
                - price("P", False)
                - (price("B", True) - price("B", False))
            )
            assert net == -225
            triple.append((d, e, net))
    full = Counter((d["pair"], d["game"]) for d, _, _ in triple)
    joined = [
        e for e in data if e["category"] == "BR" and e["role"] != role and e["prev_took"] == ["+H"]
    ]
    return dict(
        n=len(all_rook),
        both=len(joined),
        exact=len(triple),
        games=len(full),
        repeated=sum(v > 1 for v in full.values()),
        before100=sum(e["ply"] <= 100 for _, e, _ in triple),
        recapture=sum(e["recapture"] for _, e, _ in triple),
        first=sum(d["first"] for d, _, _ in triple),
        initial=sum(
            d["first"] and d["victim"]["first_move"] == d["ply"] - 1 and e["first"]
            for d, e, _ in triple
        ),
        earlier20=sum(d["start"]["earlier20"] for d, _, _ in triple),
        initial_file3=sum(d["start"]["file"] == 3 for d, _, _ in triple),
        net=sum(n for _, _, n in triple),
        hands=[[d["pair"], d["game"], d["ply"]] for d, _, _ in triple],
    )


if __name__ == "__main__":
    folder = Path(sys.argv[1])
    price = runpy.run_path(sys.argv[2])["value"]
    for n in sys.argv[3:]:
        raw = json.loads((folder / (n + ".exchange.json")).read_bytes())
        pair = [summarize(raw["events"], r, price) for r in range(2)]
        with (folder / (n + ".triple.json")).open("x") as out:
            json.dump(pair, out, separators=(",", ":"))
