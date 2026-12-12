"""測定ディレクトリの fmcs-<条件>/*/ を読み、1問1行の結果CSV fmcs-<条件>.csv を書く。

引数: <測定ディレクトリ> <条件名>

outcome は、fmcsが中断されずに解を出力した mate、手数上限以内に詰まないと判定した nomate、
制限時間で中断された timeout、制限時間を過ぎても止まらず外側の timeout に止められた killed のいずれかである。

時刻は、script が記録した画面出力の時刻（timing.txt）から求め、fmcsが解析を始めて最初の進捗行
「解析時間：0秒」を出した時点を0秒とする（wineの起動時間を含めない）。
  first_mate_s  最初の「N手詰を検出しました」または「N手の早詰を検出しました」の表示
  confirmed_s   進捗行の検出解数が初めて1以上になった時点（早詰の確認と手順の整理を終えて解を出力した時点）
  done_s        中断されずに終わった実行の最後の進捗行（検討完了または余詰打切）
confirmed は、出力ファイル out.fmo に、中断より前に確定した解があるかどうかで判定する。
"""
import bisect, csv, re, sys
from pathlib import Path

B, cond = Path(sys.argv[1]), sys.argv[2]
ESC = re.compile(rb"\x1b\[[0-9;?]*[A-Za-z]|\x1b\][^\x07]*\x07")
T = re.compile(r"解析時間：(?:(\d+)時間\s*)?(?:(\d+)分\s*)?(?:(\d+)秒)?\s*展開局面数：([\d,]+)\s*(?:検出解数：(\d+)|到達深度：(\d+))\s*(\S*)")


def screen_bytes(text):
    """fmcsがcp932で出した文字列が、wineの画面出力（cp437として読んでUTF-8にしたもの）に現れるときのバイト列。"""
    return re.escape(text.encode("cp932").decode("cp437").encode("utf-8"))


START = re.compile(screen_bytes("解析時間："))
FIRST = re.compile(rb"([0-9]+)" + screen_bytes("手") + rb"(?:" + screen_bytes("の早") + rb")?" + screen_bytes("詰を検出しました"))
SOLVED = re.compile(screen_bytes("検出解数：") + rb"\s*[1-9]")
INTERRUPT = re.compile(screen_bytes("中断"))


class Screen:
    """画面の記録からエスケープ列を除いたバイト列と、その各位置が出力された時刻。"""

    def __init__(self, d):
        raw = (d / "screen.raw.log").read_bytes()
        offset = raw.index(b"\n") + 1  # 1行目は script の見出しであり、時刻の記録に含まれない。
        self.chunk_offsets, self.chunk_times, t = [], [], 0.0
        for line in (d / "timing.txt").read_text().splitlines():
            kind, delay, rest = line.split(" ", 2)
            t += float(delay)  # 各行の時刻は、行の種類を問わず直前の行からの経過秒数である。
            if kind == "O":
                self.chunk_offsets.append(offset); self.chunk_times.append(t)
                offset += int(rest)
        if not self.chunk_offsets:
            raise ValueError(f"{d}: 画面出力の時刻の記録がない")
        pieces, self.clean_starts, self.raw_starts, pos, clean_len = [], [], [], 0, 0
        for m in list(ESC.finditer(raw)) + [None]:
            end = m.start() if m else len(raw)
            if end > pos:
                self.clean_starts.append(clean_len); self.raw_starts.append(pos)
                pieces.append(raw[pos:end]); clean_len += end - pos
            pos = m.end() if m else end
        self.clean = b"".join(pieces)

    def time_at(self, clean_pos):
        i = bisect.bisect_right(self.clean_starts, clean_pos) - 1
        raw_pos = self.raw_starts[i] + clean_pos - self.clean_starts[i]
        return self.chunk_times[max(0, bisect.bisect_right(self.chunk_offsets, raw_pos) - 1)]


def secs(m):
    h, mi, s = (int(x) if x else 0 for x in m.group(1, 2, 3))
    return h * 3600 + mi * 60 + s


def nodes(m):
    return int(m.group(4).replace(",", ""))


rows = []
for p in csv.DictReader(open(B / "problems.csv")):
    d = B / f"fmcs-{cond}" / p["id"]
    text = (d / "out.fmo").read_bytes().decode("cp932")
    screen = Screen(d)
    exit_code = re.search(r"exit=(\d+)", (d / "status.txt").read_text()).group(1)
    ply = int(re.search(r"中将棋最善詰 (\d+)手", text).group(1))
    interrupted = "中断" in text
    cut = text.find("中断") if interrupted else len(text)
    # 中断後に出力される「最初に検出した詰手順」は早詰の確認を経ていないので、確定した解に数えない。
    solved = next((m for m in T.finditer(text[:cut]) if m.group(5) and int(m.group(5)) > 0), None)
    solution_len = int(re.search(r"まで (\d+)手", text[solved.end():cut]).group(1)) if solved else ""
    no_mate = not interrupted and solved is None and "不詰" in text.split("以上")[0]
    if exit_code == "124":
        outcome = "killed"
    elif interrupted:
        outcome = "timeout"
    elif solved:
        outcome = "mate"
    elif no_mate:
        outcome = "nomate"
    else:
        raise ValueError(f"{p['id']}: 出力を分類できない")
    finished = outcome in ("mate", "nomate")
    start = START.search(screen.clean)
    if start is None:
        raise ValueError(f"{p['id']}: 解析の開始を画面の記録から読めない")
    t0 = screen.time_at(start.start())
    first = FIRST.search(screen.clean)
    solved_on_screen = SOLVED.search(screen.clean)
    stop = INTERRUPT.search(screen.clean)
    if solved and (solved_on_screen is None or (stop and solved_on_screen.start() > stop.start())):
        raise ValueError(f"{p['id']}: 確定した解の表示を画面の記録から読めない")
    progress = list(START.finditer(screen.clean))
    lines = list(T.finditer(text))
    rss = re.search(r"Maximum resident set size \(kbytes\): (\d+)", (d / "time.txt").read_text())
    rows.append({
        "id": p["id"], "ply_limit": ply, "outcome": outcome,
        "first_mate_len": int(first.group(1)) if first else "",
        "first_mate_s": f"{screen.time_at(first.start()) - t0:.3f}" if first else "",
        "confirmed": bool(solved), "solution_len": solution_len,
        "confirmed_s": f"{screen.time_at(solved_on_screen.start()) - t0:.3f}" if solved else "",
        "confirmed_fmcs_s": secs(solved) if solved else "", "confirmed_nodes": nodes(solved) if solved else "",
        "n_solutions": int(lines[-1].group(5)) if finished and lines[-1].group(5) else "",
        "final_status": lines[-1].group(7) if finished else "",
        "done_s": f"{screen.time_at(progress[-1].start()) - t0:.3f}" if finished else "",
        # 外側の timeout に止められた実行は、出力ファイルに進捗行を1つも書かずに終わることがある。
        "final_fmcs_s": secs(lines[-1]) if lines else "", "final_nodes": nodes(lines[-1]) if lines else "",
        "startup_s": f"{t0:.3f}", "wall_s": f"{screen.chunk_times[-1]:.3f}",
        "exit": exit_code, "max_rss_mb": round(int(rss.group(1)) / 1024),
    })
with open(B / f"fmcs-{cond}.csv", "w", newline="") as f:
    w = csv.DictWriter(f, fieldnames=list(rows[0]))
    w.writeheader(); w.writerows(rows)
outcomes = {o: sum(r["outcome"] == o for r in rows) for o in ("mate", "nomate", "timeout", "killed")}
print(cond, outcomes, "詰みを発見", sum(r["first_mate_len"] != "" for r in rows),
      "解を確定", sum(r["confirmed"] for r in rows))
