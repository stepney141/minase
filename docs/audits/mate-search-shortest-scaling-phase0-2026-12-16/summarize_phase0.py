#!/usr/bin/env python3
"""フェーズ0の測定結果（run_phase0.py が書いたJSON）を集計し、監査報告の表とsummary.jsonを作る。"""

from __future__ import annotations

import argparse
import json
import statistics
from pathlib import Path

DET_KEYS = (
    "verified",
    "core",
    "verification",
    "reason",
    "visits",
    "nodes",
    "research_nodes",
    "verifier_positions",
    "store_failures",
    "researches",
    "contradictions",
    "reuses",
)


def load(path: Path) -> list[dict]:
    payload = json.loads(path.read_text(encoding="utf-8"))
    if "records" in payload:
        return payload["records"]
    return [r for recs in payload["by_hash"].values() for r in recs]


def stage(record: dict) -> str:
    if record["error"] is not None:
        return "前提外"
    verified = record["stats"]["verified"]
    if verified != "mate":
        return {"nomate": "不詰", "unknown": "不明"}[verified]
    shortest = record.get("shortest")
    if shortest is None:
        return "詰み"
    if shortest["status"] != "exact":
        return "上界"
    if shortest["line"] != "restored":
        return "最短確定"
    cook = record.get("cook")
    if cook is None:
        return "本手順復元"
    return "余詰検査完了" if cook["status"] in ("found", "none") else "本手順復元"


def probe_sum(records: list[dict], name: str, key: str) -> int:
    return sum(int(r["probes"].get(name, {}).get(key, 0)) for r in records)


def cond_summary(records: list[dict]) -> dict:
    valid = [r for r in records if r["error"] is None]
    out = {
        "total": len(records),
        "mate": sum(1 for r in valid if r["stats"]["verified"] == "mate"),
        "nomate": sum(1 for r in valid if r["stats"]["verified"] == "nomate"),
        "unknown": len(records)
        - sum(1 for r in valid if r["stats"]["verified"] in ("mate", "nomate")),
        "exact": sum(
            1 for r in valid if (r.get("shortest") or {}).get("status") == "exact"
        ),
        "exact_and_restored": sum(
            1
            for r in valid
            if (r.get("shortest") or {}).get("status") == "exact"
            and r["shortest"]["line"] == "restored"
        ),
        "cooks_complete": sum(
            1 for r in valid if (r.get("cook") or {}).get("status") in ("found", "none")
        ),
        "contradictions": sum(int(r["stats"]["contradictions"]) for r in valid),
        "store_failures": sum(int(r["stats"]["store_failures"]) for r in valid),
        "trailing_escape_violations": sum(
            1
            for r in valid
            if r["trailing_escape_violation"] or r["cook_trailing_escape_violation"]
        ),
        "visits": sum(int(r["stats"]["visits"]) for r in valid),
        "nodes": sum(int(r["stats"]["nodes"]) for r in valid),
        "verifier_positions": sum(int(r["stats"]["verifier_positions"]) for r in valid),
        "reuses": sum(int(r["stats"]["reuses"]) for r in valid),
        "total_s": round(sum(int(r["stats"]["total_us"]) for r in valid) / 1e6, 2),
    }
    if any("lb" in r["probes"] for r in records):
        skipped = sum(
            probe_sum(records, "lb", k)
            for k in ("skip_depth0", "skip_repeat", "skip_shallow")
        )
        inserts = probe_sum(records, "lb", "inserts")
        out["lb"] = {
            "swaps": probe_sum(records, "lb", "swaps"),
            "inserts": inserts,
            "hits": probe_sum(records, "lb", "hits"),
            "back_edges": probe_sum(records, "lb", "back_edges"),
            "passed_frames": probe_sum(records, "lb", "passed_frames"),
            "skip_depth0": probe_sum(records, "lb", "skip_depth0"),
            "skip_repeat": probe_sum(records, "lb", "skip_repeat"),
            "skip_shallow": probe_sum(records, "lb", "skip_shallow"),
            "skip_shallow_share": (
                round(probe_sum(records, "lb", "skip_shallow") / skipped, 4)
                if skipped
                else None
            ),
            "max_peak_records": max(
                int(r["probes"].get("lb", {}).get("peak_records", 0)) for r in records
            ),
            "face_records": max(
                int(r["probes"].get("lb", {}).get("face_records", 0)) for r in records
            ),
            "mean_pieces_per_record": (
                round(probe_sum(records, "lb", "piece_bytes") / inserts, 2)
                if inserts
                else None
            ),
        }
    if any("core" in r["probes"] for r in records):
        out["core"] = {
            k: probe_sum(records, "core", k)
            for k in ("handoff", "rep_resolved", "rep_dropped", "closed_repeats")
        }
    return out


def per_record(records: list[dict]) -> list[dict]:
    rows = []
    for r in records:
        if r["error"] is not None:
            rows.append({"id": r["id"], "stage": "前提外"})
            continue
        s = r["stats"]
        shortest = r.get("shortest") or {}
        uppers = [x["plies"] for x in r["stages"] if x["name"] in ("exists", "upper")]
        rows.append(
            {
                "id": r["id"],
                "hash_mib": r["hash_mib"],
                "stage": stage(r),
                "plies": shortest.get("plies", len(r["moves"]) or None),
                "reason": shortest.get("reason", s["reason"]),
                "first_upper": uppers[0] if uppers else None,
                "upper_updates": max(len(uppers) - 1, 0),
                "visits": s["visits"],
                "nodes": s["nodes"],
                "verifier_positions": s["verifier_positions"],
                "store_failures": s["store_failures"],
                "reuses": s["reuses"],
                "core_s": round(int(s["core_us"]) / 1e6, 3),
                "verify_s": round(int(s["verify_us"]) / 1e6, 3),
                "total_s": round(int(s["total_us"]) / 1e6, 3),
                "max_rss_mib": (
                    round(r["max_rss_kib"] / 1024, 2)
                    if r.get("max_rss_kib") is not None
                    else None
                ),
                "stages": [
                    {"name": x["name"], "plies": x["plies"], "visits": x["visits"]}
                    for x in r["stages"]
                ],
                "probes": r["probes"],
            }
        )
    return rows


def identical(a: list[dict], b: list[dict]) -> dict:
    differing = [
        x["id"]
        for x, y in zip(a, b, strict=True)
        if x["id"] != y["id"]
        or (x["error"] is None) != (y["error"] is None)
        or (
            x["error"] is None
            and (
                any(x["stats"][k] != y["stats"][k] for k in DET_KEYS)
                or x["moves"] != y["moves"]
                or x.get("shortest") != y.get("shortest")
                or x.get("cook") != y.get("cook")
            )
        )
    ]
    return {"records": len(a), "differing": differing}


def s_summary(records: list[dict]) -> dict:
    return {
        "verified": [r["stats"]["verified"] for r in records],
        "answer_len": [len(r["moves"]) for r in records],
        "visits": [r["stats"]["visits"] for r in records],
        "total_s": [round(int(r["stats"]["total_us"]) / 1e6, 3) for r in records],
        "core_s": [round(int(r["stats"]["core_us"]) / 1e6, 3) for r in records],
        "verify_s": [round(int(r["stats"]["verify_us"]) / 1e6, 3) for r in records],
        "verify_s_median": round(
            statistics.median(int(r["stats"]["verify_us"]) for r in records) / 1e6, 3
        ),
        "total_s_median": round(
            statistics.median(int(r["stats"]["total_us"]) for r in records) / 1e6, 3
        ),
        "max_rss_mib": [round(r["max_rss_kib"] / 1024, 2) for r in records],
        "max_rss_mib_max": round(max(r["max_rss_kib"] for r in records) / 1024, 2),
    }


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--dir", type=Path, required=True)
    parser.add_argument("--out-json", type=Path, required=True)
    args = parser.parse_args()

    summary: dict = {"conditions": {}, "identical": {}}
    for path in sorted(args.dir.glob("*-cond-*.json")):
        tag, cond = path.stem.split("-cond-")
        records = load(path)
        entry: dict = {"summary": cond_summary(records)}
        if cond == "s":
            entry["trials"] = s_summary(records)
        if cond in ("ns", "ms", "s", "v"):
            entry["records"] = per_record(records)
        summary["conditions"].setdefault(cond, {})[tag] = entry
    for cond, tags in summary["conditions"].items():
        pairs = [("p12expand", "p6expand"), ("base", "p3"), ("base", "p4")]
        for a, b in pairs:
            if a in tags and b in tags:
                summary["identical"][f"{cond}:{a}={b}"] = identical(
                    load(args.dir / f"{a}-cond-{cond}.json"),
                    load(args.dir / f"{b}-cond-{cond}.json"),
                )
    args.out_json.write_text(
        json.dumps(summary, indent=2, ensure_ascii=False), encoding="utf-8"
    )
    for cond, tags in summary["conditions"].items():
        for tag, entry in tags.items():
            print(cond, tag, json.dumps(entry["summary"], ensure_ascii=False))
    print(json.dumps(summary["identical"], ensure_ascii=False))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
