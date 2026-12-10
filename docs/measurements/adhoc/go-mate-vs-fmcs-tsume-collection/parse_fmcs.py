"""測定ディレクトリの fmcs-<条件>/*/ を読み、1問1行の結果CSV fmcs-<条件>.csv を書く。

引数: <測定ディレクトリ> <条件名>
outcome は、fmcsが中断されずに解を出力した mate、手数上限以内に詰まないと判定した nomate、
制限時間で中断された timeout、制限時間を過ぎても止まらず外側の timeout に止められた killed のいずれかである。
/ENSSM を指定しても、fmcsは最初の詰みを見つけた後に手順の整理（変化と早詰の除去）を行うので、
最初の詰みを見つけた問題でも timeout や killed になることがある。詰みを見つけたかどうかは first_mate_len で判定する。
first_mate_* は、画面の「N手詰を検出しました」の直前の進捗行（約2秒おき）の値であり、実際より早い。
"""
import csv, re, sys
from pathlib import Path

B, cond = Path(sys.argv[1]), sys.argv[2]
T = re.compile(r"解析時間：(?:(\d+)時間\s*)?(?:(\d+)分\s*)?(?:(\d+)秒)?\s*展開局面数：([\d,]+)\s*(?:検出解数：(\d+)|到達深度：(\d+))\s*(\S*)")


def secs(m):
    h, mi, s = (int(x) if x else 0 for x in m.group(1, 2, 3))
    return h * 3600 + mi * 60 + s


def nodes(m):
    return int(m.group(4).replace(",", ""))


rows = []
for p in csv.DictReader(open(B / "positions.csv")):
    d = B / f"fmcs-{cond}" / p["id"]
    text = (d / "out.fmo").read_bytes().decode("cp932")
    screen = re.sub(r"\x1b\[[0-9;?]*[A-Za-z]|\x1b\][^\x07]*\x07", "", (d / "screen.raw.log").read_text("utf-8", "replace"))
    screen = screen.encode("cp437", "replace").decode("cp932", "replace")
    status = (d / "status.txt").read_text()
    exit_code = re.search(r"exit=(\d+)", status).group(1)
    ply = int(re.search(r"中将棋最善詰 (\d+)手", text).group(1))
    interrupted = "中断" in text
    cut = text.find("中断") if interrupted else len(text)
    lens = [int(x) for x in re.findall(r"まで (\d+)手", text[:cut])]
    if exit_code == "124":
        outcome, times, lens = "killed", list(T.finditer(screen)), []
    elif lens:
        outcome, times = "mate", list(T.finditer(text))
    elif not interrupted and "不詰" in text.split("以上")[0]:
        outcome, times = "nomate", list(T.finditer(text))
    elif interrupted:
        outcome, times = "timeout", list(T.finditer(text))
    else:
        raise ValueError(f"{p['id']}: 出力を分類できない")
    solved = next((m for m in times if m.group(5) and int(m.group(5)) > 0 and m.start() < cut), None) if outcome == "mate" else None
    first = re.search(r"(\d+)手(?:の早)?詰を検出しました", screen)
    before = list(T.finditer(screen[:first.start()])) if first else []
    rss = re.search(r"Maximum resident set size \(kbytes\): (\d+)", (d / "time.txt").read_text())
    rows.append({
        "id": p["id"], "ply_limit": ply, "outcome": outcome,
        "solution_len": lens[0] if lens else "",
        "solved_s": secs(solved) if solved else "", "solved_nodes": nodes(solved) if solved else "",
        "first_mate_len": first.group(1) if first else "",
        "first_mate_s": (secs(before[-1]) if before else 0) if first else "",
        "first_mate_nodes": (nodes(before[-1]) if before else 0) if first else "",
        "final_s": secs(times[-1]), "final_nodes": nodes(times[-1]),
        "wall_s": re.search(r"wall=([\d.]+)", status).group(1),
        "exit": exit_code,
        "max_rss_mb": round(int(rss.group(1)) / 1024),
    })
with open(B / f"fmcs-{cond}.csv", "w", newline="") as f:
    w = csv.DictWriter(f, fieldnames=list(rows[0]))
    w.writeheader(); w.writerows(rows)
outcomes = {o: sum(r["outcome"] == o for r in rows) for o in ("mate", "nomate", "timeout", "killed")}
print(cond, outcomes, "詰みを発見", sum(r["first_mate_len"] != "" for r in rows))
