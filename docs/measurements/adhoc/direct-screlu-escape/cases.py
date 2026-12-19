"""Find rooks and bishops taken before their first move and check both sides' choices."""

import json
import runpy
import subprocess
import sys
from collections import Counter
from pathlib import Path


def cases(api, folder, replay, engine, name, recorded):
    rules = json.loads(Path("data/matches", name, "manifest.json").read_bytes())["canonical_rules"]
    start = api["parse_board"](api["START"])
    games = runpy.run_path(str(folder / "departures.py"))["games"]
    saved = (folder / (name + ".jsonl")).read_bytes().splitlines()
    rays = (folder / (name + ".rays.jsonl")).read_bytes().splitlines()
    states = replay["final_states"](engine, name, list(games(api, name)))
    observed = Counter()
    for (moves, side), data, ray, state in zip(games(api, name), saved, rays, states, strict=True):
        row = json.loads(data)
        if not row["valid"]:
            continue
        assert len(moves) == row["plies"] and side + 1 == row["game"]
        quiet = {(int(b), k + str(f)): x[2] >= 20 for b, k, f, *_, x in json.loads(ray)}
        entries = replay["lifecycle"](api, start, moves, state)
        for pos, (k, owner, _) in start.items():
            e = entries[pos]
            if k not in "rb" or "moved" in e or "lost" not in e:
                continue
            lost = e["lost"]
            assert lost >= 2 and (lost - 1) % 2 != owner
            role = int(owner != side)
            nameplate = k + str(api["owner_square"](owner, *pos)[0])
            inactive = quiet[role, nameplate]
            observed[(role, k, "all")] += 1
            if inactive:
                observed[(role, k, "quiet")] += 1
            yield dict(
                name=name,
                pair=row["pair"],
                game=row["game"],
                side=role,
                own=("black", "white")[owner],
                file=pos[0],
                kind=k,
                tag=nameplate,
                quiet=inactive,
                rules=",".join(rules),
                ply=lost,
                preset=lost - 1 <= len(row["opening"]["moves"]),
                moves=moves[: lost + 1],
            )
    for role, stats in enumerate(recorded):
        for k in "rb":
            for group in ("all", "quiet"):
                assert observed[role, k, group] == stats[group]["end"][k]["never_moved_lost"]


def report(row):
    return {
        "total": 1,
        "preset": row["preset"],
        "ply100": row["ply"] <= 100,
        "quiet": row["quiet"],
        "attacked": row["attacked"],
        "open": row["open"],
        "escape": row["escape"] is not None,
        "other": row["other"] is not None,
        "neither": row["escape"] is None and row["other"] is None,
        "can": row["can"],
        "recaptured": row["recaptured"],
        "took_before": row["prior"] > 0,
        "took_after": row["obtained"] > 0,
        "unanswered": row["prior"] == 0 and row["obtained"] == 0,
        "avoidable_unanswered": row["escape"] is not None
        and row["prior"] == 0
        and row["obtained"] == 0,
    }


if __name__ == "__main__":
    module, folder, source, engine, output = map(Path, sys.argv[1:])
    api = runpy.run_path(str(module))
    replay = runpy.run_path(str(source))
    seen = set()
    with (output / "cases.jsonl").open("x") as out, (output / "safe.jsonl").open("x") as choices:
        for line in (folder / "trajectories.jsonl").read_bytes().splitlines():
            prior = json.loads(line)
            name = prior["run"]
            if "=" in name:
                continue
            group = list(cases(api, folder, replay, engine, name, prior["result"]))
            data = "".join(json.dumps(x, separators=(",", ":")) + "\n" for x in group)
            results = subprocess.check_output(
                [output / "target/release/escape"], input=data, text=True
            )
            summary = {s: {k: Counter() for k in "rb"} for s in (0, 1)}
            for who, reply in zip(group, results.splitlines(), strict=True):
                who.update(json.loads(reply))
                safe = who.pop("safe")
                assert (safe[0] if safe else None) == who["escape"]
                assert len(safe) == len(set(safe))
                print(json.dumps(safe, separators=(",", ":")), file=choices)
                last = who.pop("moves")
                who["line"] = last[who["ply"] - 2 :]
                key = (name, who["pair"], who["game"], who["side"], who["tag"])
                assert key not in seen
                seen.add(key)
                assert who["escape"] is None or who["open"]
                assert who["other"] != who["line"][0]
                assert not who["recaptured"] or who["obtained"]
                summary[who["side"]][who["kind"]].update(report(who))
                print(json.dumps(who, separators=(",", ":")), file=out)
            print(json.dumps(dict(run=name, summary=summary)), flush=True)
