#!/usr/bin/env python3
"""試作の版ごとに、完了条件1から5までを条件C、C2、M、およびPで判定し、診断の計数を合算する。

python3 summarize_gate.py <出力先> <基準のタグ> <対照の入力で測った基準のタグ> <版のタグ>... --out gate.json

版のタグ `<t>` について、元の入力の出力 `<t>-cond-{c,c2,m,p}.json` と、対照の入力の出力
`<t>ctl-cond-{c,c2}.json` を読む。条件1は、C と C2 を対照の入力で測った基準と、M と P を基準と比べる。
条件2は、版の元の入力の結果と対照の入力の結果を比べる。
"""

from __future__ import annotations

import argparse
from collections import Counter
from pathlib import Path

from measure import CONDS, read_json, write_json
from verify import (agreement, compare, cond_p_summary, health, keyed, label, lost_stages, matches,
                    stable, summarize_cond_m_visits)


def records(out, tag, cond):
    return read_json(out / f"{tag}-cond-{cond.lower()}.json")["records"]


def regression(cond, base, cand):
    failures = []
    for key, a, z in matches(keyed(base), keyed(cand)):
        issue = [f"candidate: {e}" for e in health(z, CONDS[cond])] + agreement(a, z)
        issue += [f"lost {stage}" for stage in lost_stages(cond, a, z)]
        if issue:
            failures.append(dict(problem=label(key), issues=issue))
    return failures


def diagnostics(rows):
    total = Counter()
    for row in rows:
        for line in row["diag"]:
            total.update({k: v for k, v in line.items() if isinstance(v, int)})
    return dict(total)


def outcomes(rows):
    count = Counter(f"{r['stats'].get('verification')}/{r['stats'].get('reason')}" for r in rows)
    return dict(sorted(count.items()))


def gate(out, base, control, tag):
    result = dict(tag=tag, regression={}, identical={}, diag={}, outcomes={})
    rows = {}
    for cond in ("C", "C2", "M", "P"):
        rows[cond] = records(out, tag, cond)
        reference = records(out, control if cond in ("C", "C2") else base, cond)
        result["regression"][cond] = regression(cond, reference, rows[cond])
        result["diag"][cond] = diagnostics(rows[cond])
        result["outcomes"][cond] = outcomes(rows[cond])
    for cond in ("C", "C2"):
        other = records(out, tag + "ctl", cond)
        diff = compare(*(keyed([stable(r, ignore_input=True) for r in side]) for side in (rows[cond], other)))
        result["identical"][cond] = dict(compared=len(other), differences=len(diff),
                                         problems=[d["problem"] for d in diff])
    result["cond_m"] = summarize_cond_m_visits(records(out, base, "M"), rows["M"])
    result["cond_p"] = cond_p_summary(records(out, base, "P")[0], rows["P"][0])
    result["cond_p"]["candidate_visits"] = rows["P"][0]["stats"]["visits"]
    result["cond_p"]["candidate_verifier_positions"] = rows["P"][0]["stats"]["verifier_positions"]
    result["conditions"] = {
        "1": not any(result["regression"].values()),
        "2": not any(v["differences"] for v in result["identical"].values()),
        "3": result["cond_m"]["within_105_visits_s"] and result["cond_m"]["within_105_visits_l"],
        "4": result["cond_p"]["completed"],
        "5": result["cond_p"]["within_105_visits_shortest"],
    }
    result["passed"] = all(result["conditions"].values())
    return result


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("out_dir", type=Path)
    parser.add_argument("base")
    parser.add_argument("control")
    parser.add_argument("tags", nargs="+")
    parser.add_argument("--out", required=True, type=Path)
    args = parser.parse_args()
    report = [gate(args.out_dir, args.base, args.control, tag) for tag in args.tags]
    write_json(args.out, report)
    for row in report:
        m, p = row["cond_m"], row["cond_p"]
        print(f"{row['tag']:9} conditions={row['conditions']} "
              f"M: S={m['candidate_visits_s']} ({m['ratio_visits_s']:.4f}) L={m['candidate_visits_l']} "
              f"({m['ratio_visits_l']:.4f}) total={m['candidate_total_visits']} "
              f"P: visits={p['candidate_visits']} S={p['candidate_visits_shortest']} "
              f"({p['ratio_visits_shortest']:.4f}) failures={p['required_failures']}")


if __name__ == "__main__":
    main()
