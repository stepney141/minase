"""run_probe.py の出力を集計する。

引数: <問題の一覧 problems.csv> <出力ディレクトリ> <実行ディレクトリ>...
実行ディレクトリごとの <問題ID>.stderr（照会ごとの probe-query 行）と <問題ID>.stdout（USIの出力）を読み、
出力ディレクトリに queries-<実行名>.csv（1照会1行）と problems-<実行名>.csv（1問1行）を書き、要約を標準出力に出す。

照会の種類は、工程（stage）、根の手番、および結果（mate、nomate など）で分ける。
計数の tag は、2 が工程2の照会、3 が手順を1手ずつ復元する照会、4 が余詰の候補手の照会を表す。手順の復元は
工程4で見つけた余詰の手順にも使うので、tag が 3 の照会のうち、本手順の復元の完了（mate-stage name=main_line）
より後のものは工程4に数える。工程ごとの訪問数は、mate-stage の行の訪問数の差から求める。
verifier は検証器が再生した局面数、dup_within はそのうち同じ検証の中で「局面、残り手数、証明か反証か」の組が
既出だった数、seen_before は同じ検証で初めて現れた組のうち、それより前の検証で再生済みだった数である。
"""
import csv, re, statistics as st, sys
from pathlib import Path

problems = {r["id"]: r for r in csv.DictReader(open(sys.argv[1]))}
out = Path(sys.argv[2])
INT = ["depth", "limit", "visits", "core_visits", "nodes", "core_nodes", "research_nodes", "researches", "verifier",
       "core_us", "verify_us", "research_us", "rep_drop_proof", "rep_drop_disproof", "cutoff_store", "indep_store",
       "one_nodes", "known_nodes", "dup_within", "seen_before", "saturated", "total_visits"]
BUCKETS = ["0-1", "2-3", "4-7", "8-15", "16+"]


def pct(a, b):
    return f"{100 * a / b:.1f}%" if b else "-"


for run in sys.argv[3:]:
    run = Path(run)
    queries, rows = [], []
    for err in sorted(run.glob("*.stderr")):
        pid = err.name[:-len(".stderr")]
        qs = [dict(item.split("=", 1) for item in line.split()[1:]) for line in err.read_text().splitlines()
              if line.startswith("probe-query ")]
        text = (run / f"{pid}.stdout").read_text()
        stage = {m[0]: (int(m[1]), int(m[2]), int(m[3]) / 1e6) for m in
                 re.findall(r"mate-stage name=(exists|shortest|main_line|cooks) plies=(\d+) visits=(\d+) time_us=(\d+)", text)}
        stats = re.search(r"mate-stats (.*)", text)
        if not qs or stats is None:
            continue
        stats = dict(item.split("=", 1) for item in stats.group(1).split())
        visits = int(stats["visits"])
        reached = {name: value[1] for name, value in stage.items()}
        for q in qs:
            in_main_line = "main_line" not in reached or int(q["total_visits"]) <= reached["main_line"]
            q["stage"] = {"2": 2, "3": 3 if in_main_line else 4, "4": 4}[q["tag"]]
            queries.append({"id": pid, "stage": q["stage"], "tag": q["tag"], "side": q["side"], "outcome": q["outcome"],
                            **{k: q[k] for k in INT}})
        total = lambda key, pred=lambda q: True: sum(int(q[key]) for q in qs if pred(q))
        final = next((q for q in qs if q["tag"] == "2" and q["outcome"] in ("nomate", "verify-incomplete", "core-interrupted")), None)
        stage3_def = lambda q: q["stage"] == 3 and q["side"] == "defender"
        first3 = next((q for q in qs if stage3_def(q)), None)
        end2 = reached.get("shortest", visits)
        end3 = reached.get("main_line", visits)
        last = qs[-1]
        pos = [int(x) for x in last.get("pos_by_remaining_total", "0,0,0,0,0").split(",")]
        rows.append({
            "id": pid, "collection_plies": problems[pid]["limit"],
            "first_upper_bound": stage["exists"][0] if "exists" in stage else "",
            "shortest": stage["shortest"][0] if "shortest" in stage else "",
            "restored": "main_line" in stage, "reason": stats["reason"], "visits": stats["visits"],
            "stage1_visits": stage["exists"][1] if "exists" in stage else "",
            "stage2_visits": end2 - reached["exists"],
            "stage2_queries": sum(q["stage"] == 2 for q in qs),
            "stage2_final_outcome": final["outcome"] if final else "",
            "stage2_final_visits": final["visits"] if final else "",
            "stage2_final_core_visits": final["core_visits"] if final else "",
            "stage2_final_verifier": final["verifier"] if final else "",
            "stage2_final_unique": int(final["verifier"]) - int(final["dup_within"]) if final else "",
            "stage3_visits": end3 - end2,
            "stage3_defender_queries": sum(stage3_def(q) for q in qs),
            "stage3_first_defender_verifier": first3["verifier"] if first3 else "",
            "stage3_defender_visits": total("visits", stage3_def),
            "stage3_defender_verifier": total("verifier", stage3_def),
            "stage3_defender_unique": total("verifier", stage3_def) - total("dup_within", stage3_def),
            "stage3_defender_seen_before": total("seen_before", stage3_def),
            "stage3_attacker_visits": total("visits", lambda q: q["stage"] == 3 and q["side"] == "attacker"),
            "stage4_visits": visits - end3,
            "stage4_queries": sum(q["stage"] == 4 for q in qs),
            "bounded_verifier": total("verifier"), "bounded_dup": total("dup_within"),
            "one_nodes": total("one_nodes"), "known_nodes": total("known_nodes"), "researches": total("researches"),
            "research_nodes": total("research_nodes"), "rep_drop_disproof": total("rep_drop_disproof"),
            "saturated": total("saturated"),
            "verifier_positions": stats["verifier_positions"],
            "under_repeat": last.get("under_repeat_total", ""),
            **{f"positions_remaining_{b}": p for b, p in zip(BUCKETS, pos)},
            "core_s": f"{int(stats['core_us']) / 1e6:.2f}", "verify_s": f"{int(stats['verify_us']) / 1e6:.2f}",
            "research_s": f"{int(stats['research_us']) / 1e6:.2f}", "total_s": f"{int(stats['total_us']) / 1e6:.2f}",
        })
    for name, data in (("queries", queries), ("problems", rows)):
        with open(out / f"{name}-{run.name}.csv", "w", newline="") as f:
            w = csv.DictWriter(f, fieldnames=list(data[0]))
            w.writeheader(); w.writerows(data)

    print(f"== {run.name}: {len(rows)}問")
    print("id 作品集の手数 最初の上界 最短 本手順 | 訪問数 工程1 工程2 工程3 工程4 | 工程2の最後の照会: 検証器の局面 種類 倍率 | "
          "工程3の受け方の照会: 回数 訪問数 検証器の局面 種類 既出の割合 最初の照会の検証器の局面 攻め方の照会の訪問数 | 上限つき検証の重複 | 反復の下 | "
          "再探索/1手で足りる節点 | 探索核 検証器 再探索（秒）")
    for r in sorted(rows, key=lambda r: (int(r["collection_plies"]), r["id"])):
        if int(r["visits"]) < 3_000_000:
            continue
        ratio = (f"{int(r['stage2_final_verifier']) / int(r['stage2_final_unique']):.0f}倍"
                 if r["stage2_final_unique"] not in ("", 0) else "-")
        print(r["id"], r["collection_plies"], r["first_upper_bound"], r["shortest"] or "-", "復元" if r["restored"] else r["reason"], "|",
              f"{int(r['visits']):,}", f"{int(r['stage1_visits']):,}", f"{r['stage2_visits']:,}", f"{r['stage3_visits']:,}", f"{r['stage4_visits']:,}", "|",
              f"{int(r['stage2_final_verifier'] or 0):,}", f"{int(r['stage2_final_unique'] or 0):,}", ratio, "|",
              r["stage3_defender_queries"], f"{r['stage3_defender_visits']:,}",
              f"{r['stage3_defender_verifier']:,}", f"{r['stage3_defender_unique']:,}",
              pct(r["stage3_defender_seen_before"], r["stage3_defender_unique"]),
              f"{int(r['stage3_first_defender_verifier'] or 0):,}", f"{r['stage3_attacker_visits']:,}", "|",
              pct(r["bounded_dup"], r["bounded_verifier"]), "|",
              pct(int(r["under_repeat"] or 0), int(r["verifier_positions"])), "|",
              pct(r["researches"], r["one_nodes"]), "|", r["core_s"], r["verify_s"], r["research_s"])
    if len(rows) >= 20:
        print("作品集の手数の帯ごと（問題数、本手順を復元した問題数、総訪問数の中央値、工程2と工程3が総訪問数に占める割合の中央値、"
              "上限つき検証の重複の割合の中央値、工程2の最後の照会の倍率の中央値）")
        for lo, hi in ((3, 15), (17, 25), (27, 39), (41, 71)):
            band = [r for r in rows if lo <= int(r["collection_plies"]) <= hi]
            amp = [int(r["stage2_final_verifier"]) / int(r["stage2_final_unique"]) for r in band
                   if r["stage2_final_unique"] not in ("", 0)]
            share = [(r["stage2_visits"] + r["stage3_visits"]) / int(r["visits"]) for r in band]
            dup = [r["bounded_dup"] / r["bounded_verifier"] for r in band if r["bounded_verifier"]]
            print(f"  {lo}〜{hi}手: {len(band)}問, 復元 {sum(r['restored'] for r in band)}, "
                  f"総訪問数 {st.median(int(r['visits']) for r in band):,.0f}, 工程2+3 {100 * st.median(share):.1f}%, "
                  f"重複 {100 * st.median(dup):.1f}%, 倍率 {st.median(amp):.1f}倍 (最大 {max(amp):.0f}倍)")
        print("  集計用の集合が上限に達した問題:", [r["id"] for r in rows if r["saturated"]])
