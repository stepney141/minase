"""Fix only the first differing move. Use the same opponent and search settings thereafter."""

import json
import runpy
import sys
from contextlib import ExitStack
from pathlib import Path


def sample(folder, leads, work, nodes):
    tool = runpy.run_path(str(folder / "play.py"))
    design = json.loads((folder / "design.json").read_bytes())
    cases = tool["records"](design, leads, 1)
    cfg = tool["config"](design)["both"]
    rows = json.loads((work / f"moves-{nodes}.json").read_bytes())
    assert len(rows) == len({r["index"] for r in rows}) > 0
    for j, entry in enumerate(rows):
        i = entry["index"]
        r = cases[i]
        before = entry["prefix"]
        assert len(before) + 1 == entry["ply"] and entry["ply"] <= 100
        start = r["moves"] + before
        assert len(start) % 2 == r["side"]
        choices = {}
        for label in ("both", "release"):
            move, available, chosen, check, _, _ = entry[label]
            assert available and chosen == check
            record = json.loads((folder / f"1-{nodes}" / f"{i:04}-{label}.json").read_bytes())
            assert record["key"] == r["key"] and record["moves"][: entry["ply"]] == before + [move]
            choices["check" if chosen else "other"] = move
        assert set(choices) == {"check", "other"}
        yield j, entry, r, start, choices, cfg


def run(folder, leads, work, base, usi, nodes, limit):
    assert limit in (20000, 80000)
    api = runpy.run_path(str(usi))
    engine = runpy.run_path(str(base / "direct-screlu-vertical-exchange/choose.py"))["engine"]
    play = runpy.run_path(str(base / "direct-screlu-opening-files/continue.py"))["play"]
    dest = work / f"forced-{nodes}-{limit}"
    dest.mkdir(exist_ok=True)
    for j, entry, r, start, choices, cfg in sample(folder, leads, work, nodes):
        for k in ("check", "other") if j % 2 == 0 else ("other", "check"):
            out = dest / f"{entry['index']:04}-{k}.json"
            expected = dict(key=r["key"], ply=entry["ply"], label=k, nodes=limit, source=nodes)
            if out.is_file():
                prior = json.loads(out.read_bytes())
                assert (
                    all(prior[a] == b for a, b in expected.items())
                    and prior["moves"][0] == choices[k]
                )
                continue
            with ExitStack() as stack:
                players = [stack.enter_context(engine(api, cfg, r["rules"])) for _ in range(2)]
                result = play(api, players, start, [choices[k]], limit, r["rules"])
            assert result["moves"][0] == choices[k]
            with out.open("x") as f:
                json.dump({**expected, **result}, f, separators=(",", ":"))
        print(nodes, j, entry["index"], flush=True)


if __name__ == "__main__":
    run(*map(Path, sys.argv[1:6]), *map(int, sys.argv[6:]))
