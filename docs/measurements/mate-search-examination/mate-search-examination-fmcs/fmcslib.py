"""fmcsの出力（out.fmo）の解析、minaseの審判（USI）の呼び出し、盤面の計算、および最善手順のグラフの読み込み。"""
from __future__ import annotations

import os
import re
import shutil
import subprocess
from dataclasses import dataclass, field
from pathlib import Path

# ---------------------------------------------------------------------------
# 升と着手

SQ = r"[1-9a-c][1-9A-C]"
USI_SQ = re.compile(r"\d+[a-l]")


def fm_square(text):
    """fmcsの升（筋1〜9,a〜c、段1〜9,A〜C）をUSIの升名にする。"""
    return f"{int(text[0], 16)}{chr(ord('a') + int(text[1], 16) - 1)}"


def split_move(mv):
    """USIの着手を（移動元、経由升またはNone、移動先、成）に分ける。"""
    promote = mv.endswith("+")
    sqs = USI_SQ.findall(mv)
    if len(sqs) == 2:
        return sqs[0], None, sqs[1], promote
    return sqs[0], sqs[1], sqs[2], promote


def square_xy(sq):
    return int(sq[:-1]), ord(sq[-1]) - ord("a") + 1


# ---------------------------------------------------------------------------
# 盤面（拡張SFEN）

# 駒の種類の番号（設計書「本手順の選択」）。
KIND_NUMBER = {k: i + 1 for i, k in enumerate("pilafcsgtmvbrhdoxqne")} | {"k": 21}
# 字母の対応: p歩 i仲 l香 a反 f豹 c銅 s銀 g金 t虎 m横 v竪 b角 r飛 h馬 d龍 o麒 x鳳 q奔 n獅 e醉 k玉
FM_PIECE = {  # fmcsの駒の1文字表記 → (SFENの字母, 成駒か)。不明な字は None にして照合を省く。
    "歩": ("p", False), "仲": ("i", False), "香": ("l", False), "反": ("a", False), "豹": ("f", False),
    "猛": ("f", False), "銅": ("c", False), "銀": ("s", False), "金": ("g", False), "盲": ("t", False),
    "虎": ("t", False), "横": ("m", False), "竪": ("v", False), "角": ("b", False), "飛": ("r", False),
    "馬": ("h", False), "龍": ("d", False), "麒": ("o", False), "鳳": ("x", False), "奔": ("q", False),
    "獅": ("n", False), "醉": ("e", False), "玉": ("k", False), "王": ("k", False),
    "象": ("e", False),
    "と": ("p", True), "豕": ("i", True), "卒": ("i", True), "白": ("l", True), "駒": ("l", True), "鯨": ("a", True), "ク": ("f", True),
    "黄": ("c", True), "立": ("s", True), "ヒ": ("g", True), "鹿": ("t", True), "太": ("e", True),
    "本": ("x", True), "師": ("o", True), "猪": ("m", True), "牛": ("v", True), "マ": ("b", True),
    "リ": ("r", True), "鷹": ("h", True), "鷲": ("d", True),
}
# fmcsが成れる移動で不成を生成しない8種（香車、反車、盲虎、角行、飛車、龍馬、龍王、醉象）。
NO_DECLINE = set("latbrhde")


def parse_board(sfen):
    """拡張SFENの盤面を {升名: (字母, 先手か, 成駒か)} にする。"""
    board = {}
    for r, row in enumerate(sfen.split()[0].split("/")):
        f, i, promoted = 12, 0, False
        while i < len(row):
            c = row[i]
            if c.isdigit():
                j = i
                while j < len(row) and row[j].isdigit():
                    j += 1
                f -= int(row[i:j]); i = j
                continue
            if c == "+":
                promoted = True
            else:
                board[f"{f}{chr(ord('a') + r)}"] = (c.lower(), c.isupper(), promoted)
                promoted = False
                f -= 1
            i += 1
    return board


def identity(sfen):
    """局面の同一性（盤上の全駒、手番、獅子を取った升、成りの保留）。手数の欄を除く。"""
    board, side, lion, _n, deferred = sfen.split()
    return board, side, lion, deferred


def deferred_squares(sfen):
    d = sfen.split()[4]
    return set() if d == "-" else set(d.split(","))


def finish_score(sfen, attacker_black):
    """詰上がりの4つの値（駒の総数、囲む長方形の升の数、攻め方の値の和、受け方の値の和）。"""
    board = parse_board(sfen)
    xs = [square_xy(s) for s in board]
    area = (max(x for x, _ in xs) - min(x for x, _ in xs) + 1) * (max(y for _, y in xs) - min(y for _, y in xs) + 1)
    value = lambda k, p: 2 * KIND_NUMBER[k] + (5 if p else 0)
    att = sum(value(k, p) for k, black, p in board.values() if black == attacker_black)
    dfd = sum(value(k, p) for k, black, p in board.values() if black != attacker_black)
    return len(board), area, att, dfd


def score_key(score):
    """小さいほど先になる比較キー（駒数が少ない、面積が小さい、攻め方の値が大きい、受け方の値が小さい）。"""
    return score[0], score[1], -score[2], score[3]


# ---------------------------------------------------------------------------
# 審判

class Referee:
    """minaseをUSIで動かし、合法手、終局の状態、および拡張SFENを照会する。結果は保持して再利用する。"""

    def __init__(self, engine, eval_file, rules="JCSA"):
        self.proc = subprocess.Popen([str(engine), "--protocol", "usi"], stdin=subprocess.PIPE,
                                     stdout=subprocess.PIPE, text=True)
        self.send("usi"); self.until("usiok")
        self.send(f"setoption name RuleSet value {rules}")
        self.send(f"setoption name EvalFile value {eval_file}")
        self.send("isready"); self.until("readyok")
        self.cache = {}

    def send(self, command):
        self.proc.stdin.write(command + "\n"); self.proc.stdin.flush()

    def until(self, prefix):
        out = []
        while line := self.proc.stdout.readline():
            line = line.rstrip("\r\n")
            if line.startswith(("info string error:", "error")):
                raise RuntimeError(line)
            out.append(line)
            if line == prefix or line.startswith(prefix + " "):
                return out
        raise RuntimeError("engine EOF")

    def _position(self, sfen, moves):
        self.send("usinewgame")
        self.send(f"position sfen {sfen}" + (" moves " + " ".join(moves) if moves else ""))

    def query(self, sfen, moves):
        """（終局の状態, 合法手の一覧, 拡張SFEN）。着手列が受け付けられなければ RuntimeError。"""
        key = (sfen, tuple(moves))
        if key not in self.cache:
            self._position(sfen, moves)
            self.send("state")
            state = self.until("state")[-1].split(" status ", 1)[1]
            legal = []
            if state == "ongoing":
                self.send("moves")
                legal = self.until("moves")[-1].split()[1:]
            self.send("d")
            out, = [l for l in self.until("rights-zobrist") if l.startswith("sfen ")]
            self.cache[key] = (state, legal, out.removeprefix("sfen "))
        return self.cache[key]

    def state(self, sfen, moves):
        return self.query(sfen, moves)[0]

    def legal(self, sfen, moves):
        return self.query(sfen, moves)[1]

    def sfen(self, sfen, moves):
        return self.query(sfen, moves)[2]

    def close(self):
        self.send("quit"); self.proc.wait(timeout=60)


def dump_form(mv, board):
    """USIの着手を、グラフの書き出しの表記にする（じっとは移動元を2回並べる。空の経由升は書かない）。"""
    frm, mid, to, promote = split_move(mv)
    if mid is not None and mid not in board:
        mid = None
    return frm + (mid or "") + to + ("+" if promote else "")


# ---------------------------------------------------------------------------
# fmcsの出力

TOKEN = re.compile(
    rf"^(?P<first>{SQ}同|{SQ}|同)(?:-(?P<second>{SQ}))?(?P<piece>[^<0-9a-cA-C成生居-]+)"
    rf"(?P<prom>成|生)?(?:<(?P<from>{SQ})|(?P<stay>居))$")
NOTE = re.compile(r"^(変化|余詰|非限定)：(\d+)手目〔([^〕]+)〕(以下|から(\d+)手目まで|獲順)$")
FINAL = re.compile(r"^(最終手前変化|最終手余詰)〔([^〕]+)〕$")
PROGRESS = re.compile(r"解析時間：.*?(?:検出解数：(\d+)|到達深度：(\d+))\s*(\S*)")
DIAGRAM_ROW = re.compile(r"^[一二三四五六七八九ＡＢＣ]\|(.{24})\|")


@dataclass
class FmNote:
    kind: str            # 変化、余詰、非限定、最終手前変化、最終手余詰
    move_no: int | None  # 分岐の手の手数（1始まり）。最終手の2種は本手順の長さから後で決める。
    token: str
    until: int | None = None   # 非限定の「m手目まで」
    capture_order: bool = False  # 非限定の「獲順」
    raw: str = ""


@dataclass
class FmOutput:
    status: str                 # complete（検討完了または余詰打切）、timeout（中断）、nomate、unknown
    final_word: str
    declared: int | None        # 問題が指定した手数
    main: list[str] = field(default_factory=list)   # 本手順の着手（fmcsの表記）
    main_confirmed: bool = False   # 本手順が、早詰の確認と選択を経たものか（中断の前に出力されたか）
    notes: list[FmNote] = field(default_factory=list)
    extra_lines: list[list[str]] = field(default_factory=list)  # 中断のときに出力された余詰の手順
    start_diagram: list[str] = field(default_factory=list)
    solutions: int | None = None


def _moves_block(lines, i):
    """i行目から「… まで N手」で終わる着手の行を読む。（着手列, 手数, 次の行番号）または None。"""
    tokens = []
    while i < len(lines):
        parts = lines[i].split()
        if len(parts) >= 2 and parts[-2] == "まで" and re.fullmatch(r"\d+手", parts[-1]):
            tokens += parts[:-2]
            if all(TOKEN.match(t) for t in tokens) and tokens:
                return tokens, int(parts[-1][:-1]), i + 1
            return None
        if not parts or not all(TOKEN.match(t) for t in parts):
            return None
        tokens += parts
        i += 1
    return None


def parse_fmo(path):
    text = Path(path).read_bytes().decode("cp932")
    lines = [l.rstrip() for l in text.splitlines()]
    declared = re.search(r"中将棋最善詰 (\d+)手", text)
    out = FmOutput("unknown", "", int(declared.group(1)) if declared else None)
    # 開始図（最初の盤面）。
    rows = [m.group(1) for m in (DIAGRAM_ROW.match(l.strip()) for l in lines) if m]
    out.start_diagram = rows[:12]
    interrupted_at = next((i for i, l in enumerate(lines) if "中断" in l), None)
    blocks = []
    i = 0
    while i < len(lines):
        got = _moves_block(lines, i) if lines[i].strip() else None
        if got:
            blocks.append((i, got[0], got[1]))
            i = got[2]
        else:
            i += 1
    for start, tokens, n in blocks:
        if len(tokens) != n:
            raise ValueError(f"{path}: 手順の長さが「まで {n}手」と合わない")
        before_interrupt = interrupted_at is None or start < interrupted_at
        if not out.main:
            out.main, out.main_confirmed = tokens, before_interrupt
        else:
            out.extra_lines.append(tokens)
    for l in lines:
        s = l.strip()
        if m := NOTE.match(s):
            out.notes.append(FmNote(m.group(1), int(m.group(2)), m.group(3),
                                    int(m.group(5)) if m.group(5) else None, m.group(4) == "獲順", s))
        elif m := FINAL.match(s):
            out.notes.append(FmNote(m.group(1), None, m.group(2), raw=s))
        elif re.match(r"^(変化|余詰|非限定|最終手前変化|最終手余詰)[：〔]", s):
            raise ValueError(f"{path}: 注記の行を読めない: {s}")
    progress = [m for m in (PROGRESS.search(l) for l in lines) if m]
    out.final_word = progress[-1].group(3) if progress else ""
    out.solutions = int(progress[-1].group(1)) if progress and progress[-1].group(1) else None
    if interrupted_at is not None:
        out.status = "timeout"
    elif out.final_word in ("検討完了", "余詰打切") and out.main:
        out.status = "complete"
    elif "不詰" in text and not out.main:
        out.status = "nomate"
    return out


def diagram_to_board(rows):
    """fmcsの盤面の12行を {升名: (駒の字, 受け方か)} にする。"""
    board = {}
    for r, row in enumerate(rows):
        for c in range(12):
            mark, piece = row[2 * c], row[2 * c + 1]
            if piece != "・":
                board[f"{12 - c}{chr(ord('a') + r)}"] = (piece, mark in "v~")
    return board


def token_to_usi(token, prev_dest, board, legal):
    """fmcsの着手の表記をUSIの着手にする。

    prev_dest は直前の着手の移動先（「同」の指す升）。board は着手前の盤面（経由升が空かどうかを見る）。
    移動元、移動先、経由升、および成否は表記から決まるので、合法手の一覧 legal は、
    「同-XX」の形で経由升が書かれていない場合（XXが直前の移動先と同じ升のとき、fmcsは経由升を省く）に、
    経由升で駒を取る合法手を1つに決めるためだけに使う。
    返り値は（USIの着手, 移動先の升, 駒の字）。読めない表記と、1つに決まらない表記は ValueError。
    """
    m = TOKEN.match(token)
    if not m:
        raise ValueError(f"着手の表記を読めない: {token}")
    first = m.group("first")
    if first == "同":
        if prev_dest is None:
            raise ValueError(f"「同」の指す升がない: {token}")
        first_sq = prev_dest
    else:
        first_sq = fm_square(first[:2])
    promote = "+" if m.group("prom") == "成" else ""
    if m.group("stay"):
        if not m.group("second"):
            raise ValueError(f"居喰いの升を読めない: {token}")
        origin = fm_square(m.group("second"))
        return origin + first_sq + origin, origin, m.group("piece")
    origin = fm_square(m.group("from"))
    if m.group("second"):
        dest = fm_square(m.group("second"))
        if first.endswith("同") and dest == first_sq:
            found = [mv for mv in legal if split_move(mv) [0] == origin and split_move(mv)[2] == dest
                     and split_move(mv)[1] is not None and mv.endswith("+") == bool(promote)]
            if len(found) != 1:
                raise ValueError(f"経由升を1つに決められない: {token}")
            return found[0], dest, m.group("piece")
        mid = first_sq if first_sq in board else ""   # 空升の経由はminaseでは別の着手にならない
        return origin + mid + dest + promote, dest, m.group("piece")
    return origin + first_sq + promote, first_sq, m.group("piece")


# ---------------------------------------------------------------------------
# 最善手順のグラフ

@dataclass
class Graph:
    root: int
    remaining: list[int]
    edges: list[list[tuple[int, str, int]]]   # 節点ごとの (生成順, 着手（書き出しの表記）, 行き先)
    counts: list[dict]


def load_graph(path):
    root, remaining, edges, counts = None, [], [], []
    with open(path) as f:
        for line in f:
            p = line.split()
            if p[0] == "edge":
                edges[int(p[1])].append((int(p[2]), p[3], int(p[4])))
            elif p[0] == "node":
                assert int(p[1]) == len(remaining)
                kv = dict(x.split("=") for x in p[2:])
                remaining.append(int(kv["remaining"]))
                edges.append([])
                counts.append(kv)
            else:
                root = int(p[1])
    return Graph(root, remaining, edges, counts)


# ---------------------------------------------------------------------------
# fmcsの実行（手順指定 /EMOVES）

def to_fm_square(sq):
    x, y = square_xy(sq)
    return "123456789abc"[x - 1] + "123456789ABC"[y - 1]


def usi_to_token(mv, board, legal):
    """USIの着手を、fmcsの手順指定（/EMOVES）に書く表記にする。じっとはfmcsにないので ValueError。

    移動先（と経由升）、成否、および移動元を書き、駒の字は書かない。成保留駒は駒の字を書くと合わず、
    「同」は移動先の指定にならない（どちらも実機で確かめた）ので、どちらも使わない。
    成れる移動の不成には「生」を付ける。
    """
    frm, mid, to, promote = split_move(mv)
    if frm == to:
        if mid is None or mid not in board:
            raise ValueError("じっとはfmcsの表記にない")
        return f"{to_fm_square(mid)}-{to_fm_square(frm)}居"
    suffix = "成" if promote else ("生" if mv + "+" in legal else "")
    head = f"{to_fm_square(mid)}-" if mid is not None and mid in board else ""
    return f"{head}{to_fm_square(to)}{suffix}<{to_fm_square(frm)}"


def run_fmcs(workdir, exe, wineprefix, header, title, problem_line, emoves=(), options=("/L100",), limit_min=5,
             launcher=()):
    """fmcsを1回実行する。workdir に p.fmi、out.fmo、screen.raw.log を書く。同じ入力と
    オプションで実行済みなら（request.txt）、実行しない。

    launcher は、コマンドの前に付ける起動用のコマンド（compute taskset -c 8-19 など）。
    返り値は out.fmo のパス（出力ファイルが作られなかったときは None）。
    """
    workdir = Path(workdir)
    out = workdir / "out.fmo"
    lines = [header] + ([f"/EMOVES={' '.join(emoves)}"] if emoves else []) + [f'"{title}"', problem_line]
    request = "\n".join(lines + [" ".join(options), f"/LT={limit_min}M"]) + "\n"
    done = workdir / "request.txt"
    if not done.exists() or done.read_text(encoding="utf-8") != request:
        if workdir.exists():
            shutil.rmtree(workdir)
        workdir.mkdir(parents=True)
        (workdir / "p.fmi").write_bytes(("\r\n".join(lines) + "\r\n").encode("cp932"))
        cmd = f"wine {Path(exe).resolve()} /Ip.fmi /Oout.fmo {' '.join(options)} /LT={limit_min}M /XV"
        env = dict(os.environ, WINEPREFIX=str(Path(wineprefix).resolve()), WINEDEBUG="-all")
        subprocess.run([*launcher, "timeout", str(limit_min * 60 + 120), "script", "-f", "-q", "-e", "-c", cmd,
                        "screen.raw.log"], cwd=workdir, env=env, stdin=subprocess.DEVNULL,
                       stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
        done.write_text(request, encoding="utf-8")
    return out if out.exists() else None


def screen_text(path):
    """画面の記録（script の出力）からエスケープ列を除き、cp932 の文字列に戻す。"""
    t = Path(path).read_text("utf-8", "replace")
    t = re.sub(r"\x1b\[[0-9;?]*[A-Za-z]|\x1b\][^\x07]*\x07", "", t)
    return t.encode("cp437", "replace").decode("cp932", "replace")


def problem_file(path):
    """保存済みの p.fmi を（駒名の指定の行, 題名, 問題の行）に分ける。"""
    lines = [l for l in Path(path).read_bytes().decode("cp932").splitlines() if l.strip()]
    header, title, problem = lines
    return header.strip(), title.strip().strip('"'), problem.strip()
