"""Check the preconditions of the intervention games using the two kinds of replay."""

import json
import sys
from pathlib import Path


def results(d):
    summary = {}
    for mode in ("fresh", "retained"):
        rows = [json.loads(line) for line in (d / (mode + ".jsonl")).read_bytes().splitlines()]
        assert len(rows) == 2
        for tag, group in zip(("gc3", "rug"), rows, strict=True):
            assert group["mode"] == mode
            assert group["source"] == json.loads((d / "policy.json").read_bytes())["folders"][tag]
            full = group["searches"]
            assert len(full) == (48 if mode == "fresh" else 2)
            counts = group["totals"]
            assert counts["positions"] >= len(full)
            assert 0 <= counts["move"] <= counts["pv"] <= counts["changed"] <= counts["positions"]
            probe = group["probe"]
            if mode == "fresh":
                assert (
                    counts["positions"] == 48
                    and 0
                    <= probe["first"]
                    <= probe["reordered"]
                    <= probe["tied"]
                    <= probe["tables"]
                    and probe["reordered"] > 0
                )
                assert (
                    0 <= probe["strict"] <= probe["full"] <= probe["primary_ties"] <= probe["pairs"]
                )
            else:
                assert probe == {}
            assert all(len(x) == 3 and len(x[1]) == len(x[2]) == 64 for x in full)
            summary[mode + "-" + tag] = {"totals": counts, "probe": probe}
    for tag in ("gc3", "rug"):
        assert (
            sum(summary[m + "-" + tag]["totals"]["changed"] for m in ("fresh", "retained")) > 0
        ), tag
    return summary


if __name__ == "__main__":
    assert __debug__
    print(json.dumps(results(Path(sys.argv[1])), indent=2))
