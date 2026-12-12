"""minase と fmcs の結果を問題ごとに突き合わせて comparison.csv を書き、要約を標準出力に出す。

引数: <測定ディレクトリ>
測定ディレクトリの problems.csv、minase-any.csv、minase-full.csv、fmcs-any.csv、fmcs-full.csv、fmcs-full-n.csv、
および run.log を読む。
"""
import csv, re, statistics as st, sys
from pathlib import Path

B = Path(sys.argv[1])
BANDS = [(3, 15), (17, 25), (27, 39), (41, 71)]


def load(name):
    return {r["id"]: r for r in csv.DictReader(open(B / name))}


problems = list(csv.DictReader(open(B / "problems.csv")))
m_any, m_full = load("minase-any.csv"), load("minase-full.csv")
f_any, f_full, f_n = load("fmcs-any.csv"), load("fmcs-full.csv"), load("fmcs-full-n.csv")

rows = []
for p in problems:
    i = p["id"]
    ma, mf, fa, ff, fn = m_any[i], m_full[i], f_any[i], f_full[i], f_n[i]
    fn_done = fn["outcome"] == "mate"
    rows.append({
        "id": i, "limit": p["limit"], "noted_unsolvable": p["noted_unsolvable"],
        "minase_any": ma["verified"], "minase_any_s": ma["checkmate_s"],
        "minase_full": mf["verified"], "minase_exists_s": mf["exists_s"],
        "minase_shortest_status": mf["shortest_status"], "minase_shortest_plies": mf["shortest_plies"],
        "minase_shortest_s": mf["shortest_s"], "minase_line_status": mf["line_status"],
        "minase_main_line_s": mf["main_line_s"], "minase_cook_status": mf["cook_status"],
        "minase_cooks_s": mf["cooks_s"], "minase_full_checkmate_s": mf["checkmate_s"],
        "fmcs_any_outcome": fa["outcome"], "fmcs_any_first_len": fa["first_mate_len"],
        "fmcs_any_first_s": fa["first_mate_s"], "fmcs_any_output_s": fa["confirmed_s"],
        "fmcs_any_done_s": fa["done_s"],
        "fmcs_full_outcome": ff["outcome"], "fmcs_full_first_s": ff["first_mate_s"],
        "fmcs_full_len": ff["solution_len"], "fmcs_full_confirmed_s": ff["confirmed_s"],
        "fmcs_n_outcome": fn["outcome"], "fmcs_n_first_s": fn["first_mate_s"],
        "fmcs_n_len": fn["solution_len"], "fmcs_n_confirmed_s": fn["confirmed_s"],
        "fmcs_n_cook": {"余詰打切": "found", "検討完了": "none"}[fn["final_status"]] if fn_done else "",
        "fmcs_n_done_s": fn["done_s"] if fn_done else "",
    })
with open(B / "comparison.csv", "w", newline="") as f:
    w = csv.DictWriter(f, fieldnames=list(rows[0]))
    w.writeheader(); w.writerows(rows)

mate = [r for r in rows if r["noted_unsolvable"] == "False"]
nomate = [r for r in rows if r["noted_unsolvable"] == "True"]


def times(group, key, ok=lambda r: True):
    """条件 ok を満たし、時刻 key が記録された問題の {id: 秒}。"""
    return {r["id"]: float(r[key]) for r in group if ok(r) and r[key] != ""}


def line(label, t):
    v = sorted(t.values())
    if not v:
        return f"  {label}: 0問"
    within = " ".join(f"{s}秒以内 {sum(x <= s for x in v)}" for s in (1, 10, 60, 300))
    return (f"  {label}: {len(v)}問, {within}, 中央値 {st.median(v):.3f}秒, "
            f"90% {v[min(len(v) - 1, int(0.9 * len(v)))]:.2f}秒, 最大 {v[-1]:.2f}秒")


def versus(label, a, b):
    """双方が解いた問題での所要時間の合計と、1秒を超える差で速かった問題の数（a が minase、b が fmcs）。"""
    common = sorted(set(a) & set(b))
    print(f"  {label}: 双方 {len(common)}問, 合計 minase {sum(a[i] for i in common):.1f}秒 fmcs {sum(b[i] for i in common):.1f}秒, "
          f"minase が1秒超速い {sum(b[i] - a[i] > 1 for i in common)}問, fmcs が1秒超速い {sum(a[i] - b[i] > 1 for i in common)}問, "
          f"minase だけ {sorted(set(a) - set(b))}, fmcs だけ {sorted(set(b) - set(a))}")


def bands(label, t):
    counts = [sum(lo <= int(r["limit"]) <= hi and r["id"] in t for r in mate) for lo, hi in BANDS]
    print(f"  {label}: " + ", ".join(f"{lo}〜{hi}手 {c}" for (lo, hi), c in zip(BANDS, counts)))


print("問題数", len(rows), "作者が詰むとした作品", len(mate), "作者が不詰とした作品", len(nomate))

print("\n== 作者が詰むとした作品: 詰みを1つ示す（手数の上限はminase 256手、fmcs 255手）")
a_m = times(mate, "minase_any_s", lambda r: r["minase_any"] == "mate")
a_f_first = times(mate, "fmcs_any_first_s")
a_f_out = times(mate, "fmcs_any_output_s")
print(line("minase 検証済みの詰み手順を返す", a_m))
print(line("fmcs 詰みを発見", a_f_first))
print(line("fmcs 詰み手順を出力", a_f_out))
versus("minase の手順 対 fmcs の発見", a_m, a_f_first)
versus("minase の手順 対 fmcs の手順", a_m, a_f_out)
print("  minase の結論:", {k: sum(r["minase_any"] == k for r in mate) for k in ("mate", "nomate", "unknown")},
      "fmcs の結果:", {k: sum(r["fmcs_any_outcome"] == k for r in mate) for k in ("mate", "nomate", "timeout", "killed")})

print("\n== 作者が詰むとした作品: 最短の手数を確定する")
s_m = times(mate, "minase_shortest_s", lambda r: r["minase_shortest_status"] == "exact")
s_m_line = times(mate, "minase_main_line_s", lambda r: r["minase_line_status"] == "restored")
s_f = times(mate, "fmcs_full_confirmed_s")
s_fn = times(mate, "fmcs_n_confirmed_s")
print(line("minase 最短の手数を確定", s_m))
print(line("minase 本手順を復元", s_m_line))
print(line("fmcs（上限255手）最短の手順を出力", s_f))
print(line("fmcs（上限は作品集の手数）最短の手順を出力", s_fn))
versus("minase の本手順 対 fmcs（上限255手）", s_m_line, s_f)
versus("minase の本手順 対 fmcs（上限は作品集の手数）", s_m_line, s_fn)
print("  minase 最短未確定:", sorted(r["id"] for r in mate if r["minase_shortest_status"] != "exact"),
      "本手順未復元:", sorted(r["id"] for r in mate if r["minase_shortest_status"] == "exact" and r["minase_line_status"] != "restored"))
print("  fmcs（上限255手）の結果:", {k: sum(r["fmcs_full_outcome"] == k for r in mate) for k in ("mate", "nomate", "timeout", "killed")},
      "未確定:", sorted(r["id"] for r in mate if r["id"] not in s_f))
print("  fmcs（上限は作品集の手数）未確定:", sorted(r["id"] for r in mate if r["id"] not in s_fn))

print("\n== 作者が詰むとした作品: 余詰の検査まで終える")
c_m = times(mate, "minase_cooks_s", lambda r: r["minase_cook_status"] in ("found", "none"))
c_fn = times(mate, "fmcs_n_done_s")
# fmcsは手数の上限より短い詰みを早詰として扱い、余詰を検索しない。上限255手で最短の手数を確定してから、
# その手数を上限にしてもう一度解かせる使い方の所要時間を、2つの実行の和として求める。
c_f2 = {i: s_f[i] + c_fn[i] for i in set(s_f) & set(c_fn)
        if next(r for r in mate if r["id"] == i)["fmcs_full_len"] == next(r for r in mate if r["id"] == i)["limit"]}
print(line("minase 余詰の有無を決定", c_m))
print(line("fmcs（上限は作品集の手数）検討を完了", c_fn))
print(line("fmcs（上限255手で最短を確定した後、その手数を上限に検討。2実行の和）", c_f2))
versus("minase 対 fmcs（上限は作品集の手数）", c_m, c_fn)
versus("minase 対 fmcs（2実行の和）", c_m, c_f2)
print("  minase の余詰:", {k: sum(r["minase_cook_status"] == k for r in mate) for k in ("found", "none", "unknown", "")},
      "fmcs の余詰:", {k: sum(r["fmcs_n_cook"] == k for r in mate) for k in ("found", "none", "")})
print("  fmcs（上限255手）の最後の状態:", {k: sum(f_full[r["id"]]["final_status"] == k for r in mate)
                                  for k in sorted({f_full[r["id"]]["final_status"] for r in mate})})

print("\n== 作者が詰むとした作品: 作品集の手数の帯ごとの問題数")
bands("問題数", {r["id"]: 0 for r in mate})
for label, t in [("minase 詰み", a_m), ("fmcs 発見", a_f_first), ("fmcs 手順を出力", a_f_out),
                 ("minase 最短を確定", s_m), ("minase 本手順", s_m_line), ("fmcs（上限255手）最短", s_f),
                 ("fmcs（作品集の手数）最短", s_fn), ("minase 余詰", c_m), ("fmcs（作品集の手数）検討完了", c_fn)]:
    bands(label, t)

print("\n== 作者が不詰とした作品")
print("  minase の結論:", {k: sum(r["minase_any"] == k for r in nomate) for k in ("mate", "nomate", "unknown")})
print("  fmcs（上限255手）の結果:", {k: sum(r["fmcs_any_outcome"] == k for r in nomate) for k in ("mate", "nomate", "timeout", "killed")})
print("  fmcs（上限は作品集の手数）の結果:", {k: sum(r["fmcs_n_outcome"] == k for r in nomate) for k in ("mate", "nomate", "timeout", "killed")})
n_m = times(nomate, "minase_any_s", lambda r: r["minase_any"] == "nomate")
n_f = times(nomate, "fmcs_any_done_s", lambda r: r["fmcs_any_outcome"] == "nomate")
n_fn = {r["id"]: float(f_n[r["id"]]["done_s"]) for r in nomate if r["fmcs_n_outcome"] == "nomate"}
print(line("minase 不詰を確定", n_m))
print(line("fmcs（上限255手）不詰と判定", n_f))
print(line("fmcs（上限は作品集の手数）不詰と判定", n_fn))
versus("minase 対 fmcs（上限255手）", n_m, n_f)
print("  詰みとした問題: minase（最短の手数）", [(r["id"], r["minase_shortest_plies"]) for r in nomate if r["minase_any"] == "mate"],
      "fmcs（上限255手）", [(r["id"], r["fmcs_any_first_len"]) for r in nomate if r["fmcs_any_first_len"] != ""])

print("\n== 結論の照合（全問）")
found = lambda r: r["fmcs_any_first_len"] != ""
print("  minase が詰み、fmcs（上限255手）が不詰:", [r["id"] for r in rows if r["minase_any"] == "mate" and r["fmcs_any_outcome"] == "nomate"])
print("  minase が不詰、fmcs（上限255手）が詰みを発見:", [r["id"] for r in rows if r["minase_any"] == "nomate" and found(r)])
both = [r for r in rows if r["minase_shortest_status"] == "exact" and r["fmcs_full_len"] != ""]
print("  最短の手数: minase と fmcs（上限255手）の双方が確定", len(both), "問, 食い違い",
      [(r["id"], r["minase_shortest_plies"], r["fmcs_full_len"]) for r in both if r["minase_shortest_plies"] != r["fmcs_full_len"]])
both = [r for r in rows if r["minase_shortest_status"] == "exact" and r["fmcs_n_len"] != ""]
print("  最短の手数: minase と fmcs（上限は作品集の手数）の双方が確定", len(both), "問, 食い違い",
      [(r["id"], r["minase_shortest_plies"], r["fmcs_n_len"]) for r in both if r["minase_shortest_plies"] != r["fmcs_n_len"]])
both = [r for r in rows if r["minase_cook_status"] in ("found", "none") and r["fmcs_n_cook"] != ""]
print("  余詰の有無: 双方が決定", len(both), "問, 一致", sum(r["minase_cook_status"] == r["fmcs_n_cook"] for r in both),
      "minase だけ余詰あり", sorted(r["id"] for r in both if (r["minase_cook_status"], r["fmcs_n_cook"]) == ("found", "none")),
      "fmcs だけ余詰あり", sorted(r["id"] for r in both if (r["minase_cook_status"], r["fmcs_n_cook"]) == ("none", "found")))
print("  minase の目標 any と shortest_and_cooks で詰みと不詰の結論が異なる問題:",
      [r["id"] for r in rows if r["minase_any"] != r["minase_full"]])
gap = [float(r["minase_exists_s"]) - float(r["minase_any_s"]) for r in rows if r["minase_exists_s"] != "" and r["minase_any"] == "mate"]
print(f"  minase の最初の詰みの受理（目標 shortest_and_cooks）と目標 any の応答の時刻の差: 中央値 {st.median(gap):+.3f}秒, "
      f"最小 {min(gap):+.3f}秒, 最大 {max(gap):+.3f}秒")

print("\n== 探索量と資源")
for name, t in [("fmcs-any", f_any), ("fmcs-full", f_full), ("fmcs-full-n", f_n)]:
    rss = sorted(int(r["max_rss_mb"]) for r in t.values())
    startup = sorted(float(r["startup_s"]) for r in t.values())
    print(f"  {name}: 最大常駐メモリ 中央値 {st.median(rss):.0f} MB 最大 {rss[-1]} MB, 起動から解析開始まで 中央値 {st.median(startup):.3f}秒 最大 {startup[-1]:.3f}秒, "
          f"結果 { {k: sum(r['outcome'] == k for r in t.values()) for k in ('mate', 'nomate', 'timeout', 'killed')} }")
for name, t in [("minase-any", m_any), ("minase-full", m_full)]:
    rss = sorted(int(r["max_rss_mb"]) for r in t.values())
    # go mate を送ってから checkmate を受け取るまでの実時間と、エンジンが報告する探索の所要時間 total_us の差
    # （置換表の確保と解放、および入出力）。
    extra = sorted(float(r["checkmate_s"]) - int(r["total_us"]) / 1e6 for r in t.values())
    print(f"  {name}: 実時間と total_us の差 中央値 {st.median(extra):.3f}秒 最大 {extra[-1]:.3f}秒")
    print(f"  {name}: 最大常駐メモリ 中央値 {st.median(rss):.0f} MB 最大 {rss[-1]} MB, 総訪問数 {sum(int(r['visits']) for r in t.values()):,}, "
          f"矛盾 {sum(int(r['contradictions']) for r in t.values())}, 結論 { {k: sum(r['verified'] == k for r in t.values()) for k in ('mate', 'nomate', 'unknown')} }")

print("\n== 条件ごとの経過時間と、測定以外の負荷")
log = (B / "run.log").read_text()
marks = re.findall(r"^(\S+ \S+) (\S+) (start|end) loadavg (\S+)", log, re.M)
blocks = re.split(r"^\S+ \S+ \S+ (?:start|end) loadavg.*\n", log, flags=re.M)[1:]


def snapshot(block):
    containers = {m[0]: int(m[1]) for m in re.findall(r"container (\S+) usage_usec (\d+)", block)}
    cpus = {m[0]: (int(m[1]), int(m[2])) for m in re.findall(r"(cpu\d+)=(\d+):(\d+)", block)}
    return containers, cpus


for k in range(0, len(marks), 2):
    (t0, name, _, load0), (t1, _, _, load1) = marks[k], marks[k + 1]
    (c0, u0), (c1, u1) = snapshot(blocks[k]), snapshot(blocks[k + 1])

    def busy(lo, hi):
        b = sum(u1[f"cpu{n}"][0] - u0[f"cpu{n}"][0] for n in range(lo, hi))
        idle = sum(u1[f"cpu{n}"][1] - u0[f"cpu{n}"][1] for n in range(lo, hi))
        return 100 * b / (b + idle)

    used = {n.lstrip("/"): round((c1[n] - c0[n]) / 1e6, 1) for n in c1 if n in c0 and c1[n] - c0[n] >= 1e6}
    print(f"  {name}: {t0} 〜 {t1[11:]}, 負荷平均（開始時） {load0}, 使用率 性能コア0〜7 {busy(0, 8):.1f}% 効率コア8〜19 {busy(8, 20):.1f}%, "
          f"CPUを1秒以上使ったコンテナ（秒） {used}")
other = (B / "other-load.log").read_text().splitlines()
print("  ソルバとwineserver以外でCPUを20%以上使ったプロセスの記録（10秒ごと）:", len(other), "行")
for entry in other:
    print("   ", entry)
