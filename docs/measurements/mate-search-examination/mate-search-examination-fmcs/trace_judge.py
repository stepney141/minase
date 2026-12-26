#!/usr/bin/env python3
"""未説明の食い違いを、fmcsの探索の記録（/XX301）で判定し、discrepancies.csv と summary.json に反映する。

compare.py の後に実行する。判定の基準は 測定記録（mate-search-examination-fmcs.md） の「追加の調査」の節にある。
fmcsを、照合に使った出力と同じ条件に /XX301 を付けて実行し（記録は work/fmcs_runs/xx301/<id>/out.fmo）、
注記と本手順が照合に使った出力と一致することを確かめてから、余詰の検索の区間を調べる。
"""
import argparse
import csv
import json
from collections import Counter, defaultdict
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

import xxtrace
from compare import (EXPLAINED, INSUFFICIENT, R_MERGE, R_OMITTED, UNEXPLAINED, Ctx, Problem, compare_main, graph_notes,
                     load_fmcs, path_after)
from fmcslib import dump_form, identity, load_graph, parse_fmo, run_fmcs, split_move, token_to_usi

MET, NOT_MET, UNDECIDED, NA = "満たす", "満たさない", "判定できない", "対象外"
C_TABLE = "既知の詰みの局面への合流（表から結論を写された節点が展開されず、その先の手順が集計に入らない）"
C_PER_LINE = "手順1本ごとの分類（fmcsの木に、詰上がりが本手順と同じ手順が残っていない）"
C_SELF = "fmcsの出力がfmcs自身の本手順と矛盾する"
LINE_LIMIT = 300


def resolve_from(p, prefix, tokens):
    """記録の着手の表記の列を、prefix の後の手順としてUSIにする。"""
    moves = list(prefix)
    prev = split_move(prefix[-1])[2] if prefix else None
    for t in tokens:
        usi, dest, _ = token_to_usi(t, prev, p.board(moves), p.legal(moves))
        if usi not in p.legal(moves):
            raise ValueError(t)
        moves.append(usi); prev = dest
    return moves


def record(p, name, prefix, options, limit):
    a = p.ctx.args
    return run_fmcs(a.work / "fmcs_runs" / name, p.ctx.exe, a.wineprefix, p.header, p.title, p.problem_line,
                    p.tokens(list(prefix)), options, limit, p.ctx.launcher)


def candidate_segments(p, path, main, wanted):
    """記録 path の余詰の検索の区間のうち、起点が wanted（(分岐までの手数, 着手)の集合）の手で、
    起点の子の集合が、fmcsが本手順 main 上のその手の後の局面で生成する応手の集合と一致するものを返す。"""
    n, cache, generated, out = len(main), {}, {}, defaultdict(list)
    for start, lines in xxtrace.segments(path):
        m = xxtrace.LINE.match(lines[1]) if len(lines) > 1 else None
        if not m or not 1 <= int(m.group(2)) <= n:
            continue
        ply, token = int(m.group(2)) - 1, m.group(3)
        if (ply, token) not in cache:
            try:
                usi = token_to_usi(token, split_move(main[ply - 1])[2] if ply else None, p.board(main[:ply]),
                                   p.legal(main[:ply]))[0]
                cache[(ply, token)] = dump_form(usi, p.board(main[:ply])) if usi in p.legal(main[:ply]) else None
            except ValueError:
                cache[(ply, token)] = None
        key = (ply, cache[(ply, token)])
        if key not in wanted:
            continue
        root = xxtrace.build(lines)
        line = main[:ply] + [p.usi_of_dump(main[:ply], key[1])]
        if key not in generated:
            generated[key] = p.generated(f"gen_after/{p.id}_{ply}_{key[1].replace('+', 'p')}", line)
        board, legal, dest = p.board(line), p.legal(line), split_move(line[-1])[2]
        kids = set()
        for t in root.children:
            try:
                kids.add(token_to_usi(t, dest, board, legal)[0])
            except ValueError:
                kids.add("?" + t)
        if generated[key] is not None and kids == generated[key]:
            out[key].append((start, start + len(lines), root))
    return out


def judge(p, rows, limit):
    """問題 p の未説明の行を判定する。返り値は 行のキー → (理由の候補, 基準, 証拠の所在)。"""
    n, out = len(p.fm_main), {}
    attack = {(r["ply"], r["move"]): r for r in rows if r["minase"] and r["ply"] % 2 == 0}
    for r in rows:
        key = (r["ply"], r["move"])
        if r["minase"] is None:
            where = (f"work/fmcs_runs/forced/{p.id}_{r['ply']}_{r['move']}/out.fmo" if r["fmcs"] != "unresolved"
                     else f"照合に使ったfmcsの出力（{p.fm_source}）の本手順と注記")
            out[key] = (C_SELF, NA, where)
        elif key not in attack:
            out[key] = (C_TABLE if r["fmcs"] is None else C_PER_LINE, UNDECIDED,
                        "受け方の応手は余詰の検索の起点にならず、記録は起点より前の手順を書かないので、木の中の位置を特定できない")
    if not attack:
        return out
    if p.partial:
        for key in attack:
            out[key] = (C_PER_LINE if attack[key]["fmcs"] else C_TABLE, UNDECIDED,
                        f"fmcsが検討を終えていない（{p.partial}）ので、同じ条件の記録を取れない")
        return out
    options = ("/L1000", "/XX301") if p.fm_source != "saved" else ("/L2", "/XX301")
    path = record(p, f"xx301/{p.id}", (), options, limit)
    again = parse_fmo(path) if path else None
    rel = f"work/fmcs_runs/xx301/{p.id}/out.fmo"
    if not again or again.main != p.fm.main or [x.raw for x in again.notes] != [x.raw for x in p.fm.notes]:
        for key in attack:
            out[key] = ("", UNDECIDED, "/XX301 を付けた実行の本手順か注記が、照合に使った出力と一致しない")
        return out
    final = identity(p.ctx.sfen(p.sfen, p.fm_main))
    graph_rows = {(x["ply"], x["move"]): x for x in graph_notes(p.graph, p.path, p.dumps)}
    found = candidate_segments(p, path, p.fm_main, set(attack))
    for key, r in attack.items():
        segs = found.get(key, [])
        where = rel + " " + "、".join(f"{a}〜{b}行" for a, b, _ in segs)
        if not segs:
            out[key] = (C_PER_LINE if r["fmcs"] else C_TABLE, UNDECIDED, rel + "（この手を起点とする余詰の検索の区間がない）")
            continue
        ply = r["ply"]
        if r["fmcs"] is None:
            ok = []
            for _a, _b, root in segs:
                lines = xxtrace.complete_lines(root, n, LINE_LIMIT)
                ok.append(root.proven and root.total == n and not lines and bool(xxtrace.cut_nodes(root, n)))
            verdict = MET if all(ok) else (UNDECIDED if any(ok) else NOT_MET)
            note = {MET: f"区間{len(segs)}個のすべてで、起点は通算{n}手の詰みと決まり、{n}手目の末端に届く手順がなく、表から結論を写された未展開の節点で止まる",
                    UNDECIDED: f"区間{len(segs)}個のうち{sum(ok)}個だけが基準を満たす（記録は起点より前の手順を書かないので、本手順上の区間を区別できない）",
                    NOT_MET: "区間のすべてに、末端まで展開された同手数の手順がある"}[verdict]
            if verdict == MET and "注記した" in r.get("prefix_run", ""):
                # 対照: 分岐の直前までだけを手順指定した実行（この手が注記された）の記録。
                cpath = record(p, f"xx301_prefix/{p.id}_{ply}", p.fm_main[:ply], ("/L1000", "/XX301"), limit)
                csegs = candidate_segments(p, cpath, p.fm_main, {key}).get(key, []) if cpath else []
                if any(xxtrace.complete_lines(root, n, 1) for _a, _b, root in csegs):
                    note += (f"。対照（work/fmcs_runs/xx301_prefix/{p.id}_{ply}/out.fmo "
                             + "、".join(f"{a}〜{b}行" for a, b, _ in csegs)
                             + "）: この手が注記された手順指定の実行では、同じ手の区間に末端まで展開された手順がある")
            out[key] = (C_TABLE, verdict, f"{where}。{note}")
        else:
            same = total = 0
            stops = []
            merging = path_after(p, graph_rows[key], True)
            for _a, _b, root in segs:
                lines = xxtrace.complete_lines(root, n, LINE_LIMIT)
                total += len(lines)
                for tokens in lines:
                    line = resolve_from(p, p.fm_main[:ply], tokens)
                    same += identity(p.ctx.sfen(p.sfen, line)) == final
                stops.append(follow(p, root, merging, ply, n))
            if total >= LINE_LIMIT:
                verdict, note = UNDECIDED, f"末端まで展開された手順が{LINE_LIMIT}本以上あり、全部を調べていない"
            elif same:
                verdict, note = NOT_MET, f"末端まで展開された{total}本のうち{same}本の詰上がりが本手順と同じ図なのに、fmcsは非限定を出力していない"
            else:
                verdict = MET
                note = (f"末端まで展開された{total}本のどれも、詰上がりが本手順と違う。minaseの合流する手順は" + "／".join(stops))
            out[key] = (C_PER_LINE, verdict, f"{where}。{note}")
    return out


def follow(p, root, line, ply, n):
    """minaseの手順 line を、fmcsの木（起点 root）の中でたどり、止まる位置と理由を返す。"""
    node, prev = root, split_move(line[ply])[2]
    for k in range(ply + 1, n):
        if not node.expanded and not node.terminal:
            return f"{k}手目の後の節点（表から結論を写されて展開されていない）で止まる"
        nxt = None
        for t, child in node.children.items():
            try:
                usi, dest, _ = token_to_usi(t, prev, p.board(line[:k]), p.legal(line[:k]))
            except ValueError:
                continue
            if usi == line[k]:
                nxt = (child, dest)
        if nxt is None or not nxt[0].proven or nxt[0].total != n:
            return f"{k + 1}手目の手が、fmcsの木で同手数の詰みと決まっていない（別の手で詰ませている）"
        node, prev = nxt
    return "末端まで木にある"


def main():
    ap = argparse.ArgumentParser(description=__doc__)
    for name in ("minase-json", "problems", "fmcs-dir", "graphs", "engine", "eval-file", "wineprefix", "work", "out"):
        ap.add_argument(f"--{name}", type=Path, required=True)
    ap.add_argument("--launcher", default="compute taskset -c 8-19")
    ap.add_argument("--jobs", type=int, default=6)
    ap.add_argument("--limit-min", type=int, default=5)
    ap.add_argument("--trace-limit-min", type=int, default=60, help="/XX301 を付けた実行の制限時間（分）")
    args = ap.parse_args()
    details = {d["id"]: d for d in json.loads((args.work / "details.json").read_text(encoding="utf-8"))}
    todo = {i: [r for r in d["rows"] if r["class"] == UNEXPLAINED] for i, d in details.items()}
    todo = {i: rows for i, rows in todo.items() if rows}
    with args.problems.open(encoding="utf-8", newline="") as f:
        sfens = {r["id"]: r["sfen"] for r in csv.DictReader(f)}
    records = {r["id"]: r for r in json.loads(args.minase_json.read_text(encoding="utf-8"))["records"]}
    ctx = Ctx(args)

    def work(i):
        p = Problem(ctx, i, sfens[i], records[i], load_graph(args.graphs / f"{i}.txt"))
        load_fmcs(p)
        compare_main(p)
        return judge(p, todo[i], args.trace_limit_min)

    with ThreadPoolExecutor(args.jobs) as pool:
        verdicts = dict(zip(todo, pool.map(work, todo)))
    ctx.ref.close()

    # ---- discrepancies.csv に3列を足す ----
    src = args.out / "discrepancies.csv"
    with src.open(encoding="utf-8", newline="") as f:
        rows = list(csv.DictReader(f))
    base = [c for c in rows[0] if c not in ("additional_reason_candidate", "criterion_met", "evidence_location")]
    counts, alt = Counter(), Counter()
    for r in rows:
        v = verdicts.get(r["id"], {}).get((int(r["ply"]), r["move"])) if r["class"] == UNEXPLAINED else None
        r["additional_reason_candidate"], r["criterion_met"], r["evidence_location"] = v or ("", "", "")
        if r["class"] != UNEXPLAINED:
            alt[r["class"]] += 1
            continue
        kind = ("注記なし" if R_OMITTED in r["reason"] else "合流の有無" if R_MERGE in r["reason"] else "fmcsの出力の矛盾")
        counts[(kind, r["criterion_met"])] += 1
        alt[EXPLAINED if r["criterion_met"] == MET else INSUFFICIENT if r["criterion_met"] == UNDECIDED
            else UNEXPLAINED] += 1
    with src.open("w", encoding="utf-8", newline="") as f:
        w = csv.DictWriter(f, fieldnames=base + ["additional_reason_candidate", "criterion_met", "evidence_location"])
        w.writeheader(); w.writerows(rows)

    # ---- 本手順の違いが未説明の問題 ----
    by_key = {(r["id"], int(r["ply"])): r for r in rows if r["class"] == UNEXPLAINED and r["fmcs_note"] == "なし"}
    with (args.out / "main_lines.csv").open(encoding="utf-8", newline="") as f:
        mains = list(csv.DictReader(f))
    main_alt = Counter()
    for m in mains:
        m["criterion_met"] = m.get("criterion_met", "") if m["class"] != UNEXPLAINED else ""
        if m["class"] == UNEXPLAINED:
            r = by_key.get((m["id"], int(m["first_difference_ply"]) - 1))
            m["criterion_met"] = r["criterion_met"] if r else UNDECIDED
            main_alt[m["criterion_met"]] += 1
    with (args.out / "main_lines.csv").open("w", encoding="utf-8", newline="") as f:
        w = csv.DictWriter(f, fieldnames=list(mains[0]))
        w.writeheader(); w.writerows(mains)

    summary_path = args.out / "summary.json"
    summary = json.loads(summary_path.read_text(encoding="utf-8"))
    d = summary["discrepancies"]
    summary["additional_investigation"] = {
        "criteria": "測定記録（mate-search-examination-fmcs.md） の「追加の調査」",
        "unexplained_by_kind_and_criterion": [{"kind": k, "criterion_met": c, "count": v}
                                              for (k, c), v in sorted(counts.items())],
        "classification_with_design_reasons_only": {
            EXPLAINED: d["explained"], INSUFFICIENT: d["insufficient_evidence"], UNEXPLAINED: d["unexplained"]},
        # 基準を満たすものを説明済み、判定できないものを証拠不足、満たさないものと対象外を未説明として数え直したもの。
        "classification_if_two_fmcs_behaviours_are_added": {
            EXPLAINED: alt[EXPLAINED], INSUFFICIENT: alt[INSUFFICIENT], UNEXPLAINED: alt[UNEXPLAINED]},
        "main_line_unexplained_problems_by_criterion": dict(main_alt),
    }
    summary_path.write_text(json.dumps(summary, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")
    print(json.dumps(summary["additional_investigation"], ensure_ascii=False, indent=1))


if __name__ == "__main__":
    main()
