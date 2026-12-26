#!/usr/bin/env python3
"""設計書の完了条件の2つ目から6つ目までを、measure.py の出力から判定する。

python3 -B gate.py <訪問数の条件の基準> <同じく最終の版> <時間の条件のディレクトリ> --out gate.json

基準のファイルは base-cond-<条件>.json、最終の版は final-cond-<条件>.json という名前で読む。
時間で打ち切る条件（S、MS、B、D、T）は、3つ目の引数のディレクトリから両方を読む。
局面と手順は書かない。
"""

from __future__ import annotations

import argparse
import json
from pathlib import Path

from measure import CONDS
from verify import TIME_KEYS, health, lost_stages, required_result

VISIT_IDENTICAL = ("V", "N", "A", "C", "C2", "NS", "TAIL", "TAILH", "M0")
EXAMINED = ("L", "M", "P")
TIMED = ("S", "MS", "B", "D", "T")
UP_TO_MAIN_LINE = ("exists", "upper", "shortest", "main_line")
ATTACK_NOTES = ("cook", "non_limiting", "same_length_attack", "final_move_cook")
RSS_LIMIT_KIB = 130 * 1024
VISIT_FACTOR = 5
MIN_BOTH_COMPLETE = 61


def load(directory, tag, cond):
    obj = json.loads((directory / f"{tag}-cond-{cond.lower()}.json").read_text(encoding="utf-8"))
    cfg = CONDS[cond]
    if obj["cond"] != cond or len(obj["records"]) != cfg.count * len(cfg.hashes):
        raise ValueError(f"{tag} {cond}: wrong or incomplete records")
    return {(r["id"], r["hash_mib"]): r for r in obj["records"]}


def label(key):
    return f"{key[0]}/{key[1]}"


def stages(r, names=None):
    return [(s["name"], s["plies"], s["visits"]) for s in r["stages"] if names is None or s["name"] in names]


def stable(r):
    return ({k: v for k, v in r["stats"].items() if k not in TIME_KEYS}, stages(r),
            {k: v for k, v in (r["shortest"] or {}).items() if k != "raw"}, r["moves"])


def reached(r, name):
    return any(s["name"] == name for s in r["stages"])


def status(r):
    return (r["notes_summary"] or {}).get("status")


def note_lines(r):
    return [n["raw"] for n in r["notes"]], r["notes_summary"]["raw"], r["moves"]


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    for name in ("base", "final", "timed"):
        parser.add_argument(name, type=Path)
    parser.add_argument("--out", required=True, type=Path)
    args = parser.parse_args()

    out = {}
    data = {}
    for cond in (*VISIT_IDENTICAL, *EXAMINED, "M16"):
        data[cond] = (load(args.base, "base", cond), load(args.final, "final", cond))
    for cond in TIMED:
        data[cond] = (load(args.timed, "base", cond), load(args.timed, "final", cond))

    # 2: 矛盾、異常終了、再生の失敗は measure.py が例外で止める。ここでは記録の健全性と段階の喪失を調べる。
    failures = []
    for cond, (base, final) in data.items():
        for key, b in base.items():
            f = final[key]
            issues = [f"base: {e}" for e in health(b, CONDS[cond])]
            issues += [f"final: {e}" for e in health(f, CONDS[cond])]
            if cond in TIMED:
                issues += [f"lost {s}" for s in lost_stages(cond, b, f) if s in UP_TO_MAIN_LINE]
                issues += required_result(cond, f)
            if issues:
                failures.append(dict(condition=cond, problem=label(key), issues=issues))
    out["condition_2"] = dict(passed=not failures, failures=failures)

    # 3
    differing = {cond: [label(k) for k, b in data[cond][0].items() if stable(b) != stable(data[cond][1][k])]
                 for cond in VISIT_IDENTICAL}
    main_line = {cond: [label(k) for k, b in data[cond][0].items()
                        if stages(b, UP_TO_MAIN_LINE) != stages(data[cond][1][k], UP_TO_MAIN_LINE)]
                 for cond in EXAMINED}
    out["condition_3"] = dict(passed=not any(differing.values()) and not any(main_line.values()),
                              records={c: len(data[c][0]) for c in (*VISIT_IDENTICAL, *EXAMINED)},
                              differing=differing, main_line_differing=main_line)

    # 4
    c4 = {}
    for cond in EXAMINED:
        base, final = data[cond]
        had = [k for k, b in base.items() if reached(b, "cooks")]
        not_examined = [label(k) for k in had if not reached(final[k], "examined")]
        same = [k for k in base if base[k]["moves"] and base[k]["moves"] == final[k]["moves"]]
        found = [k for k in same if (base[k]["cook"] or {}).get("status") == "found"]
        lost = [label(k) for k in found
                if not any(n["ply"] == base[k]["cook"]["ply"] and n["move"] == base[k]["cook"]["move"]
                           and n["kind"] in ATTACK_NOTES for n in final[k]["notes"])]
        none = [k for k in same if (base[k]["cook"] or {}).get("status") == "none" and status(final[k]) == "complete"]
        extra = [label(k) for k in none if any(n["kind"] in ATTACK_NOTES[:3] for n in final[k]["notes"])]
        c4[cond] = dict(base_cooks_stage=len(had), not_examined=not_examined, same_main_line=len(same),
                        base_found=len(found), found_lost=lost, base_none_and_complete=len(none), none_extra=extra)
    out["condition_4"] = dict(passed=not any(v["not_examined"] or v["found_lost"] or v["none_extra"]
                                             for v in c4.values()), **c4)

    # 5
    base, final = data["M"]
    incomplete = [label(k) for k, f in final.items()
                  if status(f) != "complete" or f["notes_summary"].get("selection") != "selected"]
    base_visits = sum(b["stats"]["visits"] for b in base.values())
    visits = sum(f["stats"]["visits"] for f in final.values())
    deltas = {k: final[k]["max_rss_kib"] - base[k]["max_rss_kib"] for k in base}
    over = [label(k) for k, d in deltas.items() if d > RSS_LIMIT_KIB]
    worst = max(deltas, key=deltas.get)
    out["condition_5"] = dict(passed=not incomplete and visits <= VISIT_FACTOR * base_visits and not over,
                              problems=len(final), incomplete=incomplete, base_visits=base_visits, visits=visits,
                              visits_limit=VISIT_FACTOR * base_visits, visits_ratio=visits / base_visits,
                              max_rss_delta_kib=deltas[worst], max_rss_delta_problem=label(worst),
                              rss_over_limit=over, rss_limit_kib=RSS_LIMIT_KIB)

    # 6
    m, m16 = data["M"][1], data["M16"][1]
    both = [(k, (k[0], 16)) for k in m if status(m[k]) == "complete" and status(m16[(k[0], 16)]) == "complete"]
    differ = [k[0] for k, k16 in both if note_lines(m[k]) != note_lines(m16[k16])]
    out["condition_6"] = dict(passed=len(both) >= MIN_BOTH_COMPLETE and not differ,
                              complete_in_both=len(both), differing=differ)

    # 記録だけで、完了の条件にしない項目
    out["recorded"] = dict(
        l_complete=sum(status(f) == "complete" for f in data["L"][1].values()),
        p_complete=sum(status(f) == "complete" for f in data["P"][1].values()),
        t_base_cooks=sum(reached(b, "cooks") for b in data["T"][0].values()),
        t_final_examined=sum(reached(f, "examined") for f in data["T"][1].values()),
        t_final_complete=sum(status(f) == "complete" for f in data["T"][1].values()),
    )
    out["passed"] = all(out[f"condition_{i}"]["passed"] for i in range(2, 7))
    with args.out.open("x", encoding="utf-8") as f:
        json.dump(out, f, ensure_ascii=False, indent=2)
        f.write("\n")
    print(json.dumps({k: v["passed"] if isinstance(v, dict) and "passed" in v else v
                      for k, v in out.items() if k != "recorded"}, ensure_ascii=False))


if __name__ == "__main__":
    main()
