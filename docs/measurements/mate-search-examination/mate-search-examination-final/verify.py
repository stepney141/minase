#!/usr/bin/env python3
"""測定の照合結果をJSONに書き、差があれば終了コード1を返す。

python3 verify.py historical OLD.csv NEW.csv --out report.json
python3 verify.py historical OLD.csv NEW.csv --subset --out report.json
python3 verify.py identical BASE.json DIAG.json [--ignore-input] --out report.json
python3 verify.py regression BASE_DIR CAND_DIR BASE_TAG CAND_TAG [--corpus-base-tag TAG] [--include-cond-d] --out report.json

historical は結論、訪問数、手順長を比べる。--subset は条件Sの1試行などに使う。
identical は時間と常駐メモリを除いた探索統計、工程、返された手順、検討の注記の行と集計の行を比べる。
regression は余詰の行（mate-cook）を出す版どうしの比較のための処理であり、目標 examine の出力には使わない。
目標 examine を含む完了条件の判定は gate.py が行う。
--ignore-input は入力の規則の文字列を比べる対象から外し、同じ問題図を別の規則と着手列で与えた2つの実行を比べる。
regression は16条件（15条件と条件P）の解答維持を判定し、NS/MS/TAIL/TAILH（--include-cond-d 指定時はDの詰み・不詰を含む）の
到達段階の獲得、ならびに条件Mの訪問S（最短手数の確定まで）・訪問L（本手順の復元まで）・余詰検査の訪問数を集計する。
--corpus-base-tag を付けると、条件Cと条件C2の基準だけをそのタグの出力（対照の入力で測った基準）から読む。
出力の cond_p は、条件Pの候補が余詰の判定まで終えたかどうかと、最短手数の確定までの訪問数の基準比である。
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
GAIN_CONDS = ("NS", "MS", "TAIL", "TAILH")
REGRESSION_CONDS = tuple(cond for cond in CONDS if cond not in ("diag", "ME2"))
CORPUS_CONDS = ("C", "C2")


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


def stable(r, *, ignore_input=False):
    return dict(id=r["id"], hash_mib=r["hash_mib"], rules=None if ignore_input else r["rules"],
                stats={k: v for k, v in r["stats"].items() if k not in TIME_KEYS},
                stages=[{k: s[k] for k in ("name", "plies", "visits")} for s in r["stages"]],
                shortest=r["shortest"], moves=r["moves"], cook=r["cook"],
                notes=[n["raw"] for n in r["notes"]],
                notes_summary=(r["notes_summary"] or {}).get("raw"),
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


def stage_visits(r, stage_name):
    for s in r["stages"]:
        if s["name"] == stage_name:
            return s["visits"]
    return r["stats"]["visits"]


def stage_time_us(r, stage_name):
    for s in r["stages"]:
        if s["name"] == stage_name:
            return s["time_us"]
    return None


def summarize_cond_m_visits(base_records, cand_records):
    base_s = sum(stage_visits(r, "shortest") for r in base_records)
    cand_s = sum(stage_visits(r, "shortest") for r in cand_records)
    base_l = sum(stage_visits(r, "main_line") for r in base_records)
    cand_l = sum(stage_visits(r, "main_line") for r in cand_records)
    base_total = sum(r["stats"]["visits"] for r in base_records)
    cand_total = sum(r["stats"]["visits"] for r in cand_records)
    base_cooks = base_total - base_l
    cand_cooks = cand_total - cand_l

    def cooks_stage_delta_us(records):
        total = 0
        for r in records:
            ml = stage_time_us(r, "main_line")
            ck = stage_time_us(r, "cooks")
            if ml is None or ck is None:
                return None
            total += ck - ml
        return total

    base_cooks_us = cooks_stage_delta_us(base_records)
    cand_cooks_us = cooks_stage_delta_us(cand_records)
    all_s = all(exact(r) is not None for r in cand_records)
    all_l = all(restored(r) for r in cand_records)
    same_main_and_cooks = all(
        restored(b) and restored(c) and b["moves"] == c["moves"]
        and cook_status(b) in COMPLETED_COOK and cook_status(b) == cook_status(c)
        for _, b, c in matches(keyed(base_records), keyed(cand_records))
    )
    same_main_and_cook_lines = same_main_and_cooks and all(
        b["cook"] == c["cook"]
        for _, b, c in matches(keyed(base_records), keyed(cand_records))
    )
    return dict(
        base_visits_s=base_s,
        candidate_visits_s=cand_s,
        ratio_visits_s=cand_s / base_s if base_s else None,
        passes_visits_s=all_s and cand_s * 100 <= base_s * 95,
        within_105_visits_s=all_s and cand_s * 100 <= base_s * 105,
        base_visits_l=base_l,
        candidate_visits_l=cand_l,
        ratio_visits_l=cand_l / base_l if base_l else None,
        passes_visits_l=all_l and cand_l * 100 <= base_l * 95,
        within_105_visits_l=all_l and cand_l * 100 <= base_l * 105,
        base_total_visits=base_total,
        candidate_total_visits=cand_total,
        base_cooks_visits=base_cooks,
        candidate_cooks_visits=cand_cooks,
        delta_cooks_visits=cand_cooks - base_cooks,
        base_cooks_stage_us=base_cooks_us,
        candidate_cooks_stage_us=cand_cooks_us,
        delta_cooks_stage_us=(
            cand_cooks_us - base_cooks_us
            if base_cooks_us is not None and cand_cooks_us is not None
            else None
        ),
        same_main_line_and_cooks=same_main_and_cooks,
        same_main_line_and_cook_lines=same_main_and_cook_lines,
    )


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


def cond_p_summary(base, cand):
    """条件Pで、候補が余詰の判定まで終えたかどうかと、最短手数の確定までの訪問数を基準と比べる。"""
    stats, shortest, cook = cand["stats"], cand["shortest"] or {}, cand["cook"] or {}
    failures = []
    if any(stats.get(k) != v for k, v in (("verified", "mate"), ("verification", "passed"),
                                           ("reason", "none"), ("contradictions", 0))):
        failures.append("mate was not verified without contradiction")
    if stats.get("visits", 0) > 100_000_000:
        failures.append("more than 100,000,000 visits")
    if (shortest.get("status"), shortest.get("plies"), shortest.get("line")) != ("exact", 2507, "restored"):
        failures.append("shortest line of 2,507 plies was not restored")
    if not cand.get("replay_verified"):
        failures.append("principal line was not replayed")
    if (cook.get("status") not in COMPLETED_COOK or cook.get("limit") != 2507
            or cook.get("final_move") != "skipped"):
        failures.append("cook search did not finish")
    if cook.get("status") == "found" and not cand.get("cook_replay_verified"):
        failures.append("cook line was not replayed")
    base_s, cand_s = stage_visits(base, "shortest"), stage_visits(cand, "shortest")
    return dict(required_failures=failures, completed=not failures,
                base_visits_shortest=base_s, candidate_visits_shortest=cand_s,
                ratio_visits_shortest=cand_s / base_s,
                within_105_visits_shortest=exact(cand) is not None and cand_s * 100 <= base_s * 105)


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
    cond_m_summary = cond_p = None
    for cond in REGRESSION_CONDS:
        cfg = CONDS[cond]
        control = cond in CORPUS_CONDS and args.corpus_base_tag is not None
        base_tag = args.corpus_base_tag if control else args.base_tag
        b = checked_payload(args.base / f"{base_tag}-cond-{cond.lower()}.json", cond, cfg)
        c = checked_payload(args.candidate / f"{args.candidate_tag}-cond-{cond.lower()}.json", cond, cfg)
        # The control input is a rewritten copy of the corpus, so its checksum differs by design.
        for field in ("eval_file", "referee_engine") if control else ("input", "eval_file", "referee_engine"):
            if b["sha256"][field] != c["sha256"][field]:
                raise ValueError(f"{cond}: {field} differs between runs")
        if cond == "M":
            cond_m_summary = summarize_cond_m_visits(b["records"], c["records"])
        if cond == "P":
            cond_p = cond_p_summary(b["records"][0], c["records"][0])
        for key, a, z in matches(keyed(b["records"]), keyed(c["records"])):
            issue = [f"base: {e}" for e in health(a, cfg)] + [f"candidate: {e}" for e in health(z, cfg)]
            issue += agreement(a, z) + [f"lost {stage}" for stage in lost_stages(cond, a, z)]
            issue += required_result(cond, z)
            if issue:
                failures.append(dict(condition=cond, problem=label(key), issues=issue))
            if cond in GAIN_CONDS:
                targets = ("exists", "shortest", "main_line")
                allow_nomate = False
            elif cond == "D" and args.include_cond_d:
                targets = ("exists",)
                allow_nomate = True
            else:
                targets = ()
                allow_nomate = False
            a_reached, z_reached = reached(a), reached(z)
            gained = [
                stage for stage in targets
                if not a_reached[stage] and z_reached[stage]
                and (stage != "exists" or verified(z) in (DECIDED if allow_nomate else {"mate"}))
            ]
            if gained:
                improvements.append(
                    dict(condition=cond, problem=label(key), gained=gained,
                         verified=verified(z) if "exists" in gained else None)
                )
    assert cond_m_summary is not None and cond_p is not None
    adopt_gain = (not failures and bool(improvements) and cond_m_summary["within_105_visits_l"])
    return dict(
        passed=not failures,
        include_cond_d=args.include_cond_d,
        corpus_base_tag=args.corpus_base_tag,
        failures=failures,
        improvements=improvements,
        cond_m=cond_m_summary,
        cond_p=cond_p,
        adopt_for_solving=adopt_gain,
    )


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
        if mode == "identical":
            p.add_argument("--ignore-input", action="store_true")
        if mode == "regression":
            p.add_argument("base_tag")
            p.add_argument("candidate_tag")
            p.add_argument("--corpus-base-tag")
            p.add_argument("--include-cond-d", action="store_true")
    args = parser.parse_args()
    if args.mode == "regression":
        result = regression(args)
    else:
        if args.mode == "historical":
            b, c = csv_data(args.base), csv_data(args.candidate)
            diff = compare(b, c, subset=args.subset)
        else:
            b, c = (keyed([stable(r, ignore_input=args.ignore_input) for r in read_json(p)["records"]])
                    for p in (args.base, args.candidate))
            diff = compare(b, c)
        result = dict(passed=not diff, compared=len(c), differences=diff)
    write_json(args.out, result)
    print(f"{args.out}: {'passed' if result['passed'] else 'failed'}")
    return not result["passed"]


if __name__ == "__main__":
    raise SystemExit(main())
