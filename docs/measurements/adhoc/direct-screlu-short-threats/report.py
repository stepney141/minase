"""Compare the losing side's exact positive scores with a referee's three-ply proof."""

import json
import runpy
import sys
from collections import Counter
from pathlib import Path
from statistics import median

CUTOFFS = (1, 1000, 3000)
ROLES = ("candidate", "baseline")


def stats(rows):
    records = [t for r in rows for t in r["events"]]
    out = dict(
        games=len(rows),
        seen=sum(t["seen"] for t in rows),
        bounded=sum(t["bounded"] for t in rows),
        missing=sum(t["missing"] for t in rows),
        nodes=sum(t["nodes"] for t in rows),
        positive_mates=sum(t["score"]["kind"] == "mate_in" for t in records),
    )
    for threshold in CUTOFFS:
        totals = Counter()
        last = []
        for r in rows:
            good = [
                t
                for t in r["events"]
                if t["score"]["kind"] == "mate_in" or t["score"]["value"] >= threshold
            ]
            mate = [t for t in good if t["forced"] is not None]
            avoid = [t for t in mate if t["escape"]]
            assert all(t["forced"][1] in (1, 3) for t in mate)
            totals.update(
                games=bool(good),
                positive=len(good),
                short=len(mate),
                loss=bool(mate),
                one=sum(t["forced"][1] == 1 for t in mate),
                safe=len(avoid),
                escapable=bool(avoid),
            )
            if good:
                last.append(good[-1]["left"])
        out[str(threshold)] = {**totals, "last_plies": sorted(last)}
    return out


def gather(d, fixed):
    recount = runpy.run_path(str(fixed))["recount"]
    study = json.loads((d / "study.json").read_bytes())
    forced = []
    last = {k: [] for k in ROLES}
    by_run = {}
    for run in study["runs"]:
        dest = Path("data/matches") / run
        summary = json.loads((dest / "summary.json").read_bytes())
        assert not summary["interrupted"] and not summary["invocation_active"]
        standard = recount(run, 200)
        valid = sum(standard["bins"])
        with (d / (run + ".jsonl")).open() as f:
            rows = [json.loads(line) for line in f]
        assert len(rows) == valid * 2
        assert len(set(r["pair"] for r in rows)) == valid
        assert all(
            rows[i]["pair"] == rows[i + 1]["pair"]
            and rows[i]["game"] == 1
            and rows[i + 1]["game"] == 2
            for i in range(0, len(rows), 2)
        )
        decisive = []
        for r in rows:
            r["run"] = run
            assert r["missing"] + r["bounded"] + len(r["events"]) <= r["seen"]
            assert all(a["ply"] < b["ply"] for a, b in zip(r["events"], r["events"][1:]))
            assert all(t["ply"] + t["left"] == r["plies"] for t in r["events"])
            if r["result"]["kind"] == "adjudicated_draw":
                assert r["seen"] == 0 and not r["events"]
                continue
            assert r["result"]["kind"] == "adjudicated_win"
            r["role"] = ROLES[int(r["candidate"] == r["result"]["winner"])]
            decisive.append(r)
        by_run[run] = {k: stats([r for r in decisive if r["role"] == k]) for k in ROLES}
        dist = standard["ldw_by_color"]
        for k, idx in zip(ROLES, [0, 2], strict=True):
            assert by_run[run][k]["games"] == sum(v[idx] for v in dist.values())
        assert sorted(set(range(1, 201)) - {r["pair"] for r in rows}) == [
            a[0] for a in standard["excluded"]
        ]
        forced.extend(
            dict(run=run, pair=r["pair"], game=r["game"], role=r["role"], **t)
            for r in decisive
            for t in r["events"]
            if t["forced"] is not None
        )
        for row in decisive:
            if row["events"]:
                event = row["events"][-1]
                assert event["score"]["kind"] == "cp"
                last[row["role"]].append((event["left"], event["score"]["value"]))
        del rows, decisive

    def combine(blocks):
        return {
            k: (
                combine([b[k] for b in blocks])
                if isinstance(value, dict)
                else sorted(i for b in blocks for i in b[k])
                if k == "last_plies"
                else sum(b[k] for b in blocks)
            )
            for k, value in blocks[0].items()
        }

    total = combine(list(by_run.values()))
    medians = {}
    for k, records in last.items():
        rest, scores = zip(*records, strict=True)
        assert sorted(rest) == total[k]["1"]["last_plies"]
        medians[k] = dict(games=len(records), left=median(rest), score=median(scores))
    return dict(by_run=by_run, all=total, forced=forced, medians=medians)


if __name__ == "__main__":
    print(json.dumps(gather(*map(Path, sys.argv[1:]))))
