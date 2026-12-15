"""Feed original moves and the Python observations to the independent engine replay."""

import json
import runpy
import subprocess
import sys
from pathlib import Path


def verify(folder, api, name):
    codes = "L1,L2,P0,P3,R1,E1,E3"
    if name != "human2000":
        manifest = json.loads(Path("data/matches", name, "manifest.json").read_bytes())
        codes = ",".join(manifest["canonical_rules"])
    rows = [json.loads(s) for s in (folder / (name + ".jsonl")).open()]
    games = runpy.run_path(str(folder / "departures.py"))["games"]
    lines = []
    turns = observed = 0
    for (moves, j), row in zip(games(api, name), rows, strict=True):
        assert len(moves) == row["plies"]
        row.update(side=j, moves=moves[:160])
        turns += len(row["moves"])
        observed += sum(
            len(p["destinations"])
            for role in ("first", "second")
            if role in row
            for p in row[role].values()
        )
        lines.append(json.dumps(row, separators=(",", ":")))
    v = subprocess.check_output(
        [folder / "target/release/mobility", codes], input="\n".join(lines) + "\n", text=True
    )
    *data, summary = v.splitlines()
    assert list(map(int, summary.split())) == [len(rows), turns, observed] and len(data) == len(
        rows
    )
    results = {}
    full = {}
    evidence = []
    for record, line in zip(rows, data, strict=True):
        slots = {}
        for second, k, i, n, b, s, b_s, free, target, longest in json.loads(line):
            role = "second" if second else "first"
            tag = k + str(i)
            seq = record[role][tag]["destinations"][:40]
            assert (len(seq), seq.count(0)) == (n, b)
            text = "".join("x" if p else "0" for p in seq)
            assert max(map(len, text.split("x"))) == longest[0]
            assert not (b_s > min(s, b) or max(free, target) > n - b)
            m = results.setdefault(role, {}).setdefault(
                k,
                dict(
                    n=0,
                    blocked=0,
                    cover=0,
                    shared=0,
                    free=0,
                    target=0,
                    blocked20=0,
                    attacked20=0,
                    inactive20=0,
                ),
            )
            m["n"] += n
            m["blocked"] += b
            m["cover"] += s
            m["shared"] += b_s
            m["free"] += free
            m["target"] += target
            flags = slots.setdefault((role, k), set())
            for label, duration in zip(
                ("blocked20", "attacked20", "inactive20"), longest, strict=True
            ):
                if duration >= 20:
                    flags.add(label)
        evidence.append(json.loads(line))
        for (role, k), labels in slots.items():
            for label in labels:
                results[role][k][label] += 1
            for label in ("blocked20", "attacked20", "inactive20"):
                full.setdefault(role, {}).setdefault(k, {}).setdefault(label, 0)
                full[role][k][label] += int(label in labels and record["plies"] >= 100)
    counts = json.loads((folder / (name + ".json")).read_bytes())
    for role, stats in results.items():
        for k, x in stats.items():
            y = counts[role]["all"][k]
            assert (x["n"], x["blocked"], x["blocked20"]) == (y["positions"], y["blocked"], y["20"])
            assert max(x["blocked20"], x["inactive20"]) <= x["attacked20"] <= len(rows)
            assert full[role][k]["blocked20"] == y["full"]
    with (folder / (name + ".rays.jsonl")).open("x") as f:
        for r in evidence:
            print(json.dumps(r, separators=(",", ":")), file=f)
    with (folder / (name + ".rays.json")).open("x") as f:
        json.dump(
            dict(result=results, turns=turns, observed=observed, games=len(rows), full=full),
            f,
            indent=2,
        )
    print(name, codes, summary, flush=True)


if __name__ == "__main__":
    root = Path(sys.argv[1])
    api = runpy.run_path(sys.argv[2])
    for tag in sys.argv[3:]:
        verify(root, api, tag)
