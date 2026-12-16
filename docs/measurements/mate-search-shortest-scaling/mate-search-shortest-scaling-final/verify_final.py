#!/usr/bin/env python3
"""設計書 mate-search-shortest-scaling の完了条件（項目2から項目9）を、測定結果のJSONから判定する。

使い方: verify_final.py --dir <JSONのディレクトリ> --out-json <出力>
ディレクトリには measure_final.py が書いた `<タグ>-cond-<条件>.json` を置く。
タグは、基準ビルドが `base`、最終ビルドが `final`、フェーズ0の最終試作が `p6expand` である。
1項目でも満たさなければ終了コード1で終わる。
"""

from __future__ import annotations

import argparse
import json
from pathlib import Path

CONDS = ("s", "v", "n", "a", "b", "c", "d", "c2", "l", "m", "t", "ns", "ms")
VISIT_FIXED = ("v", "n", "a", "c", "c2", "l", "m")
LIMIT_240S_US = 240_000_000
LIMIT_60S_US = 60_000_000
MATENRO_SHORTEST = 3257
# 探索の前に根の局面を拒否する理由。エンジンの異常終了ではない。
ROOT_REJECTIONS = ("invalid_defender_royals", "no_legal_moves")
DECIDED = ("mate", "nomate")
COOKS_COMPLETE = ("found", "none")


def load(path: Path) -> dict[tuple[str, int], dict]:
    payload = json.loads(path.read_text(encoding="utf-8"))
    if "records" in payload:
        records = payload["records"]
    else:
        records = [r for rows in payload["by_hash"].values() for r in rows]
    keyed = {(r["id"], int(r["hash_mib"])): r for r in records}
    if len(keyed) != len(records):
        raise ValueError(f"duplicate record keys in {path}")
    return keyed


def verified(record: dict) -> str | None:
    return None if record["error"] is not None else record["stats"]["verified"]


def exact_plies(record: dict) -> int | None:
    shortest = record.get("shortest")
    if shortest and shortest["status"] == "exact":
        return int(shortest["plies"])
    return None


def restored(record: dict) -> bool:
    shortest = record.get("shortest")
    return bool(shortest) and shortest["status"] == "exact" and shortest["line"] == "restored"


def cooks_complete(record: dict) -> bool:
    cook = record.get("cook")
    return bool(cook) and cook["status"] in COOKS_COMPLETE


def name(key: tuple[str, int]) -> str:
    return f"{key[0]}@{key[1]}MiB"


def health(records: dict[tuple[str, int], dict]) -> dict:
    """項目2: 矛盾、異常終了、再生の失敗、末尾の王手回避の違反。"""
    out = {
        "records": len(records),
        "contradictions": 0,
        "abnormal_errors": [],
        "replay_failures": [],
        "trailing_escape_violations": [],
    }
    for key, r in records.items():
        if r["error"] is not None:
            if r["error"] not in ROOT_REJECTIONS:
                out["abnormal_errors"].append(f"{name(key)}: {r['error']}")
            continue
        out["contradictions"] += int(r["stats"]["contradictions"])
        if (r["stats"]["verified"] == "mate" or r["moves"]) and not r["replay_verified"]:
            out["replay_failures"].append(name(key))
        if r["trailing_escape_violation"]:
            out["trailing_escape_violations"].append(name(key))
        cook = r.get("cook")
        if cook and cook["status"] == "found":
            if not r["cook_replay_verified"]:
                out["replay_failures"].append(f"{name(key)} (cook)")
            if r["cook_trailing_escape_violation"]:
                out["trailing_escape_violations"].append(f"{name(key)} (cook)")
    out["passed"] = (
        out["contradictions"] == 0
        and not out["abnormal_errors"]
        and not out["replay_failures"]
        and not out["trailing_escape_violations"]
    )
    return out


def agreement(base: dict, cand: dict) -> dict:
    """項目3: 両方が確定した結論、最短手数、および同じ本手順での余詰の有無。"""
    out = {"conclusion": [], "shortest": [], "cook_on_same_line": []}
    for key, b in base.items():
        c = cand[key]
        bv, cv = verified(b), verified(c)
        if bv in DECIDED and cv in DECIDED and bv != cv:
            out["conclusion"].append(f"{name(key)}: {bv} -> {cv}")
        bp, cp = exact_plies(b), exact_plies(c)
        if bp is not None and cp is not None and bp != cp:
            out["shortest"].append(f"{name(key)}: {bp} -> {cp}")
        if (
            restored(b)
            and restored(c)
            and b["moves"] == c["moves"]
            and cooks_complete(b)
            and cooks_complete(c)
            and b["cook"]["status"] != c["cook"]["status"]
        ):
            out["cook_on_same_line"].append(
                f"{name(key)}: {b['cook']['status']} -> {c['cook']['status']}"
            )
    out["passed"] = not any(out.values())
    return out


def nothing_lost(base: dict, cand: dict) -> dict:
    """項目4: 訪問数固定の条件で、基準が確定した結論と段階を失わない。"""
    out = {"conclusion": [], "shortest_and_line": [], "cooks": [], "base": {}, "cand": {}}
    for label, rows in (("base", base), ("cand", cand)):
        out[label] = {
            "decided": sum(verified(r) in DECIDED for r in rows.values()),
            "restored": sum(restored(r) for r in rows.values()),
            "cooks_complete": sum(cooks_complete(r) for r in rows.values()),
        }
    for key, b in base.items():
        c = cand[key]
        if verified(b) in DECIDED and verified(c) != verified(b):
            out["conclusion"].append(f"{name(key)}: {verified(b)} -> {verified(c)}")
        if restored(b) and not restored(c):
            out["shortest_and_line"].append(name(key))
        if cooks_complete(b) and not cooks_complete(c):
            out["cooks"].append(name(key))
    out["passed"] = not (out["conclusion"] or out["shortest_and_line"] or out["cooks"])
    return out


def timed_any(base: dict, cand: dict) -> dict:
    """項目5（条件Bと条件D）: 基準が240秒以内に確定した結論を失わない。"""
    out = {"base_within_240s": 0, "base_beyond_240s": [], "lost": []}
    for key, b in base.items():
        if verified(b) not in DECIDED:
            continue
        seconds = int(b["stats"]["total_us"]) / 1e6
        if int(b["stats"]["total_us"]) > LIMIT_240S_US:
            out["base_beyond_240s"].append(f"{name(key)} ({seconds:.2f}s)")
            continue
        out["base_within_240s"] += 1
        if verified(cand[key]) != verified(b):
            out["lost"].append(f"{name(key)} ({seconds:.2f}s)")
    out["passed"] = not out["lost"]
    return out


def timed_stages(base: dict, cand: dict) -> dict:
    """項目5（条件T）: 基準が240秒以内に到達した段階を失わない。"""
    reached = {
        "exists": lambda c: verified(c) == "mate",
        "shortest": lambda c: exact_plies(c) is not None,
        "main_line": restored,
        "cooks": cooks_complete,
    }
    out = {"base_within_240s": dict.fromkeys(reached, 0), "lost": {k: [] for k in reached}}
    for key, b in base.items():
        for stage, check in reached.items():
            first = b.get("stage_first", {}).get(stage)
            if first is None or int(first["time_us"]) > LIMIT_240S_US:
                continue
            out["base_within_240s"][stage] += 1
            if not check(cand[key]):
                out["lost"][stage].append(name(key))
    out["passed"] = not any(out["lost"].values())
    return out


def cond_s(base: dict, cand: dict) -> dict:
    """項目6: 条件Sの3試行と最大常駐メモリ。"""
    trials = [
        {
            "id": key[0],
            "verified": verified(r),
            "replay_verified": r["replay_verified"],
            "total_s": int(r["stats"]["total_us"]) / 1e6,
            "max_rss_mib": r["max_rss_kib"] / 1024,
        }
        for key, r in sorted(cand.items())
    ]
    base_rss = max(r["max_rss_kib"] for r in base.values()) / 1024
    cand_rss = max(t["max_rss_mib"] for t in trials)
    out = {
        "trials": trials,
        "base_max_rss_mib": round(base_rss, 2),
        "cand_max_rss_mib": round(cand_rss, 2),
        "rss_reduction_mib": round(base_rss - cand_rss, 2),
    }
    out["passed"] = (
        len(trials) == 3
        and all(
            t["verified"] == "mate"
            and t["replay_verified"]
            and t["total_s"] * 1e6 <= LIMIT_60S_US
            for t in trials
        )
        and base_rss - cand_rss >= 200
    )
    return out


def cond_m(cand: dict) -> dict:
    """項目7: 条件Mで最短手数と本手順を確定する問題が120問以上。"""
    count = sum(restored(r) for r in cand.values())
    return {"restored": count, "passed": count >= 120}


def cond_ns(base: dict, proto: dict, cand: dict) -> dict:
    """項目8: 試作が確定した作品を同じ手数で確定し、基準より1作品以上多い。"""
    out = {
        "base_restored": sorted(k[0] for k, r in base.items() if restored(r)),
        "proto_restored": sorted(k[0] for k, r in proto.items() if restored(r)),
        "cand_restored": sorted(k[0] for k, r in cand.items() if restored(r)),
        "lost_from_proto": [],
    }
    for key, p in proto.items():
        if restored(p) and not (
            restored(cand[key]) and exact_plies(cand[key]) == exact_plies(p)
        ):
            out["lost_from_proto"].append(key[0])
    out["passed"] = (
        not out["lost_from_proto"]
        and len(out["cand_restored"]) >= len(out["base_restored"]) + 1
    )
    return out


def stage_rank(record: dict) -> int:
    """到達段階: 0 不明、1 上界、2 最短確定、3 本手順復元。"""
    if verified(record) != "mate":
        return 0
    if restored(record):
        return 3
    if exact_plies(record) is not None:
        return 2
    return 1


def cond_ms(proto: dict, cand: dict) -> dict:
    """項目9: 条件MSの到達段階と上界。"""
    (p,) = proto.values()
    (c,) = cand.values()
    out = {
        "proto": {"stage": stage_rank(p), "plies": len(p["moves"]), "shortest": p["shortest"]},
        "cand": {
            "stage": stage_rank(c),
            "plies": len(c["moves"]),
            "shortest": c["shortest"],
            "visits": int(c["stats"]["visits"]),
            "max_rss_mib": round(c["max_rss_kib"] / 1024, 2),
        },
    }
    plies = len(c["moves"])
    out["passed"] = (
        stage_rank(c) >= stage_rank(p)
        and MATENRO_SHORTEST <= plies <= len(p["moves"])
        and (exact_plies(c) is None or exact_plies(c) == MATENRO_SHORTEST)
    )
    return out


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--dir", type=Path, required=True)
    parser.add_argument("--out-json", type=Path, required=True)
    args = parser.parse_args()

    def rows(tag: str, cond: str) -> dict:
        return load(args.dir / f"{tag}-cond-{cond}.json")

    base = {cond: rows("base", cond) for cond in CONDS}
    cand = {cond: rows("final", cond) for cond in CONDS}
    for cond in CONDS:
        if base[cond].keys() != cand[cond].keys():
            raise ValueError(f"condition {cond}: record sets differ")

    result = {
        "criterion_2_health": {
            build: {cond: health(data[cond]) for cond in CONDS}
            for build, data in (("base", base), ("final", cand))
        },
        "criterion_3_agreement": {cond: agreement(base[cond], cand[cond]) for cond in CONDS},
        "criterion_4_visit_fixed": {
            cond: nothing_lost(base[cond], cand[cond]) for cond in VISIT_FIXED
        },
        "criterion_5_timed": {
            "b": timed_any(base["b"], cand["b"]),
            "d": timed_any(base["d"], cand["d"]),
            "t": timed_stages(base["t"], cand["t"]),
        },
        "criterion_6_cond_s": cond_s(base["s"], cand["s"]),
        "criterion_7_cond_m": cond_m(cand["m"]),
        "criterion_8_cond_ns": cond_ns(base["ns"], rows("p6expand", "ns"), cand["ns"]),
        "criterion_9_cond_ms": cond_ms(rows("p6expand", "ms"), cand["ms"]),
    }
    passed = {
        "criterion_2": all(v["passed"] for v in result["criterion_2_health"]["final"].values()),
        "criterion_3": all(v["passed"] for v in result["criterion_3_agreement"].values()),
        "criterion_4": all(v["passed"] for v in result["criterion_4_visit_fixed"].values()),
        "criterion_5": all(v["passed"] for v in result["criterion_5_timed"].values()),
        "criterion_6": result["criterion_6_cond_s"]["passed"],
        "criterion_7": result["criterion_7_cond_m"]["passed"],
        "criterion_8": result["criterion_8_cond_ns"]["passed"],
        "criterion_9": result["criterion_9_cond_ms"]["passed"],
    }
    result["passed"] = passed
    result["all_passed"] = all(passed.values())
    args.out_json.write_text(
        json.dumps(result, indent=2, ensure_ascii=False), encoding="utf-8"
    )
    print(json.dumps(passed, ensure_ascii=False))
    return 0 if result["all_passed"] else 1


if __name__ == "__main__":
    raise SystemExit(main())
