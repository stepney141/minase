"""Count moves at each search limit and select the original continuation sample."""

import json
from pathlib import Path
import sys


def summarize(path, follow, output):
    runs = follow.read_text().splitlines()
    assert len(set(runs)) == len(runs) == 157
    rows = [json.loads(line) for line in path.read_bytes().splitlines()]
    moves = {(row["folder"], row["pair"], row["game"], row["ply"]) for row in rows}
    assert len(moves) == len(rows) == 297
    short = [r["facts"] for r in rows if r["score"] is None]
    deep = [r for r in rows if r["score"] is not None]
    assert len(short) == 90 and all(f["first"] and not f["wins"] and not f["lost"] for f in short)
    repeated = sum(r["facts"]["visits"] > 1 for r in deep)
    assert len(deep) == 207 and repeated == 198

    games = set()
    forced = cases = 0
    for row in deep:
        facts = row["facts"]
        if not (facts["lost"] and facts["avoids"]):
            continue
        folder, pair, game = row["folder"], row["pair"], row["game"]
        games.add((folder, pair, game))
        cases += 1
        defense = facts["defense"]
        two, four, six = map(set, defense["avoiding"])
        assert six <= four <= two and len(two) == facts["avoids"]
        forced += int(not four)
        assert {reason for _, reason in defense["wins"]} == {"BareKing"}
        # Check that the recorded answer passed up the immediate win.
        with (Path(folder) / "pairs" / f"{pair:020}.json").open() as stream:
            match = json.load(stream)
        index = row["ply"] - len(match["opening"]["moves"])
        turns = match["games"][game - 1]["turns"]
        assert 0 < index < len(turns) and turns[index - 1]["response"]["usi"] == row["move"]
        assert turns[index]["response"]["usi"] not in {m for m, _ in defense["wins"]}
        assert row["outcome"]["kind"] == "adjudicated_win" and row["outcome"]["winner"] != row["side"]

    assert (len(games), cases, forced) == (11, 14, 10)
    selected = [r for r in rows if r["folder"] in runs]
    assert sum("defense" in r["facts"] for r in selected) == 8
    with output.open("x") as stream:
        for row in selected:
            print(json.dumps(row, separators=(",", ":")), file=stream)
    return dict(no_iteration=len(short), depth_limit=len(deep), repeated=repeated,
                games=len(games), avoidable=cases, forced_in_four=forced)


if __name__ == "__main__":
    assert __debug__
    print(json.dumps(summarize(*map(Path, sys.argv[1:]))))
