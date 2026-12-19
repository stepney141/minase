#!/usr/bin/env python3
"""測定の照合結果をJSONに書き、差があれば終了コード1を返す。

python3 verify.py historical OLD.csv NEW.csv --out report.json
python3 verify.py historical OLD.csv NEW.csv --subset --out report.json
python3 verify.py identical BASE.json DIAG.json --out report.json
python3 verify.py regression BASE_DIR CAND_DIR BASE_TAG CAND_TAG --out report.json

historical は結論、訪問数、手順長を比べる。--subset は条件Sの1試行などに使う。
identical は時間と常駐メモリを除いた探索統計、工程、返された手順を比べる。
regression は13条件の解答維持を判定し、NS/MSの到達段階やMの余詰判定の増加を報告する。
速度による採否は alternate.py が別に判定する。
"""

from __future__ import annotations

import argparse
import csv
from pathlib import Path

from measure import CONDS, read_json, write_json

DECIDED = {"mate", "nomate"}
COMPLETED_COOK = {"found", "none"}
TIME_KEYS = {"core_us", "verify_us", "research_us", "total_us"}


def keyed(rows):
    by_key = {(r["id"], int(r["hash_mib"])): r for r in rows}
    if len(by_key) != len(rows) or not by_key:
        raise ValueError("missing records or duplicate problem/size")
    return by_key


def matches(base, candidate, *, subset=False):
    if not candidate.keys() <= base.keys() or (not subset and base.keys() != candidate.keys()):
        raise ValueError(f"coverage differs: missing={sorted(base.keys() - candidate.keys())}, "
                         f"extra={sorted(candidate.keys() - base.keys())}")
    for key, row in candidate.items():
        yield key, base[key], row


def label(key):
    return f"{key[0]}@{key[1]}MiB"


def compare(base, candidate, *, subset=False):
    return [dict(problem=label(key), differences={k: [b[k], c[k]] for k in c if b[k] != c[k]})
            for key, b, c in matches(base, candidate, subset=subset) if b != c]


def csv_data(path):
    fields = ("id", "hash_mib", "error", "verified", "visits", "answer_len")
    with path.open(encoding="utf-8", newline="") as f:
        return keyed([{k: row[k] for k in fields} for row in csv.DictReader(f)])


def stable(r):
    return dict(id=r["id"], hash_mib=r["hash_mib"], rules=r["rules"],
                stats={k: v for k, v in r["stats"].items() if k not in TIME_KEYS},
                stages=[{k: s[k] for k in ("name", "plies", "visits")} for s in r["stages"]],
                shortest=r["shortest"], moves=r["moves"], cook=r["cook"],
                replay_verified=r.get("replay_verified", False),
                cook_replay_verified=r.get("cook_replay_verified", False))


def verified(r):
    return r["stats"].get("verified")


def exact(r):
    row = r["shortest"]
    return row["plies"] if row and row["status"] == "exact" else None


def restored(r):
    return exact(r) is not None and r["shortest"]["line"] == "restored"


def cook_status(r):
    row = r["cook"]
    return row["status"] if row else None


def reached(r):
    return {
        "exists": verified(r) in DECIDED,
        "shortest": exact(r) is not None,
        "main_line": restored(r),
        "cooks": cook_status(r) in COMPLETED_COOK,
    }


def health(r, cfg):
    stats = r["stats"]
    if r["error"]:
        return []  # measure.py rejects all errors other than root precondition failures.
    failures = []
    if stats["contradictions"] or any(x and x.get("reason") == "contradiction"
                                      for x in (stats, r["shortest"], r["cook"])):
        failures.append("contradiction")
    if cfg.budget.startswith("infinite nodes "):
        if stats["visits"] > int(cfg.budget.split()[-1]):
            failures.append("visit budget exceeded")
    else:
        if any(s["time_us"] > int(cfg.budget) * 1000 for s in r["stages"]):
            failures.append("stage accepted after deadline")
        if cfg.goal == "any" and verified(r) in DECIDED and stats["total_us"] > int(cfg.budget) * 1000:
            failures.append("conclusion accepted after deadline")
    if any(s["visits"] > stats["visits"] for s in r["stages"]):
        failures.append("stage visits exceed final visits")
    if ((verified(r) == "mate" and not r.get("replay_verified"))
            or r.get("trailing_escape_violation")):
        failures.append("mate replay failed")
    if ((cook_status(r) == "found" and not r.get("cook_replay_verified"))
            or r.get("cook_trailing_escape_violation")):
        failures.append("cook replay failed")
    return failures


def agreement(base, cand):
    failures = []
    a, b = verified(base), verified(cand)
    if a in DECIDED and b in DECIDED and a != b:
        failures.append(f"conclusion {a} != {b}")
    a, b = exact(base), exact(cand)
    if a is not None and b is not None and a != b:
        failures.append(f"shortest {a} != {b}")
    a, b = cook_status(base), cook_status(cand)
    if (restored(base) and restored(cand) and base["moves"] == cand["moves"]
            and a in COMPLETED_COOK and b in COMPLETED_COOK
            and all(base["cook"][k] == cand["cook"][k] for k in ("limit", "final_move")) and a != b):
        failures.append(f"cooks on same principal line {a} != {b}")
    return failures


def lost_stages(cond, base, cand):
    if not CONDS[cond].budget.startswith("infinite nodes ") and cond not in ("B", "D", "T"):
        return []
    base_reached, cand_reached = reached(base), reached(cand)
    stage_times = {s["name"]: s["time_us"] for s in base["stages"]}
    lost = []
    for stage, was_reached in base_reached.items():
        if not was_reached or cand_reached[stage]:
            continue
        if cond in ("B", "D", "T"):
            if CONDS[cond].goal == "any" or (stage == "exists" and verified(base) == "nomate"):
                time = base["stats"]["total_us"]
            else:
                time = stage_times[stage]
            if time > 240_000_000:
                continue
        lost.append(stage)
    return lost


def required_result(cond, record):
    if cond == "S" and (verified(record) != "mate" or record["stats"]["total_us"] > 60_000_000):
        return ["mate was not verified within 60 seconds"]
    if cond == "MS" and (verified(record) != "mate" or not 0 < len(record["moves"]) <= 3257):
        return ["lost the verified upper bound of 3257 plies"]
    return []


def checked_payload(path, cond, cfg):
    obj = read_json(path)
    if (obj["cond"], obj["goal"], obj["budget"]) != (cond, cfg.goal, cfg.budget):
        raise ValueError(f"wrong settings in {path}")
    if {k: sum(r["hash_mib"] == k for r in obj["records"]) for k in cfg.hashes} != dict.fromkeys(cfg.hashes, cfg.count):
        raise ValueError(f"incomplete records in {path}")
    if any(r["hash_mib"] not in cfg.hashes for r in obj["records"]):
        raise ValueError(f"unexpected hash settings in {path}")
    return obj


def regression(args):
    failures, improvements = [], []
    for cond, cfg in CONDS.items():
        if cond == "diag":
            continue
        b = checked_payload(args.base / f"{args.base_tag}-cond-{cond.lower()}.json", cond, cfg)
        c = checked_payload(args.candidate / f"{args.candidate_tag}-cond-{cond.lower()}.json", cond, cfg)
        for field in ("input", "eval_file", "referee_engine"):
            if b["sha256"][field] != c["sha256"][field]:
                raise ValueError(f"{cond}: {field} differs between runs")
        for key, a, z in matches(keyed(b["records"]), keyed(c["records"])):
            issue = [f"base: {e}" for e in health(a, cfg)] + [f"candidate: {e}" for e in health(z, cfg)]
            issue += agreement(a, z) + [f"lost {stage}" for stage in lost_stages(cond, a, z)]
            issue += required_result(cond, z)
            if issue:
                failures.append(dict(condition=cond, problem=label(key), issues=issue))
            targets = ("exists", "shortest", "main_line") if cond in ("MS", "NS") else ("cooks",) if cond == "M" else ()
            a_reached, z_reached = reached(a), reached(z)
            gained = [stage for stage in targets if not a_reached[stage] and z_reached[stage]
                      and (stage != "exists" or verified(z) == "mate")]
            if gained:
                improvements.append(dict(condition=cond, problem=label(key), gained=gained))
    return dict(passed=not failures, failures=failures, improvements=improvements,
                adopt_for_solving=not failures and bool(improvements))


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    sub = parser.add_subparsers(dest="mode", required=True)
    for mode in ("historical", "identical", "regression"):
        p = sub.add_parser(mode)
        p.add_argument("base", type=Path)
        p.add_argument("candidate", type=Path)
        p.add_argument("--out", required=True, type=Path)
        if mode == "historical":
            p.add_argument("--subset", action="store_true")
        if mode == "regression":
            p.add_argument("base_tag")
            p.add_argument("candidate_tag")
    args = parser.parse_args()
    if args.mode == "regression":
        result = regression(args)
    else:
        if args.mode == "historical":
            b, c = csv_data(args.base), csv_data(args.candidate)
            diff = compare(b, c, subset=args.subset)
        else:
            b, c = (keyed([stable(r) for r in read_json(p)["records"]]) for p in (args.base, args.candidate))
            diff = compare(b, c)
        result = dict(passed=not diff, compared=len(c), differences=diff)
    write_json(args.out, result)
    print(f"{args.out}: {'passed' if result['passed'] else 'failed'}")
    return not result["passed"]


if __name__ == "__main__":
    raise SystemExit(main())
