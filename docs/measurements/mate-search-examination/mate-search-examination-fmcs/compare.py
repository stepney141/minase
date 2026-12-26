#!/usr/bin/env python3
"""minaseの検討（MateGoal examine）の出力を、fmcs 0.03.003の保存済みの出力と照合する。

設計書「fmcsの出力との照合」の手順1〜10を実行し、summary.json、discrepancies.csv、main_lines.csv を
--out に、作業用の中間ファイル（fmcsの再実行の出力、局面や手順を含む details.json）を --work に書く。
使い方は 測定記録（mate-search-examination-fmcs.md） にある。
"""
from __future__ import annotations

import argparse
import csv
import hashlib
import json
import re
import threading
from collections import Counter, defaultdict
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

from fmcslib import (FM_PIECE, NO_DECLINE, TOKEN, Referee, deferred_squares, diagram_to_board, dump_form,
                     finish_score, fm_square, identity, load_graph, parse_board, parse_fmo, problem_file, run_fmcs,
                     score_key, screen_text, split_move, token_to_usi, usi_to_token)

# 測定記録 docs/measurements/adhoc/fmcs-tsume-collection.md と調査メモ docs/research/fmcs-best-mate-spec.md が
# 記録した、保存済みの出力の規模。比較に使う前に突き合わせる。
EXPECTED_RUNS = 150
EXPECTED_NOTE_LINES = {"変化": 185, "非限定": 145, "余詰": 114, "最終手余詰": 72, "最終手前変化": 50}
EXPECTED_EXE_SHA256 = "35be94c3bfde3206ebbd2ff2fab987f598d6f552fdd53e8a71834b0d24328029"

EXPLAINED, INSUFFICIENT, UNEXPLAINED = "説明済み", "証拠不足", "未説明"
R_DECLINE = "不成の省略（fmcsは8種の駒の成れる移動で不成の手を生成しない）"
R_VIA = "経由升の省略（経由升だけが違う手順をfmcsが捨てる）"
R_TSUKEGUI = "規則の差：付け喰い（fmcsは歩兵・仲人を経由升で取った後の獅子の捕獲を、足の有無を見ずに除く）"
R_JITTO = "規則の差：じっと（fmcsはじっとの手を生成しない）"
R_OMITTED = "fmcsは手順指定で実行すると同手数の詰みを返すが、検討の出力に注記がない（手順6〜8の理由に当たらない）"
R_OMITTED_LINE = ("minaseの手順はfmcsでも全手が生成されて詰みになるが、fmcsの検討の出力に注記がない"
                  "（fmcsが受け方の最善を同じに判定するかは確かめていない。手順6〜8の理由に当たらない）")
R_MERGE = ("minaseは本手順へ合流するとし、fmcsは合流しない注記だけを出力する。合流する手順はfmcsでも成立する"
           "（fmcsは探索木に残った手順1本ごとに分類する。手順6〜8の理由に当たらない）")
R_NOTE_ILLEGAL = "fmcsの注記の着手が、fmcsの本手順上のその手数の局面で合法手でない（表記不明）"
R_UNKNOWN = "理由を特定できていない"


class Ctx:
    """共有する道具。審判の呼び出しは1プロセスなので、ロックで直列にする。"""

    def __init__(self, args):
        self.args = args
        self.ref = Referee(args.engine, args.eval_file)
        self.lock = threading.RLock()
        self.exe = args.fmcs_dir / "bin" / "fmcs.exe"
        self.run_locks = defaultdict(threading.Lock)
        self.launcher = tuple(args.launcher.split())

    def query(self, sfen, moves):
        with self.lock:
            return self.ref.query(sfen, list(moves))

    def sfen(self, sfen, moves):
        return self.query(sfen, moves)[2]

    def legal(self, sfen, moves):
        return self.query(sfen, moves)[1]

    def state(self, sfen, moves):
        return self.query(sfen, moves)[0]


class Problem:
    def __init__(self, ctx, pid, sfen, record, graph):
        self.ctx, self.id, self.sfen = ctx, pid, sfen
        self.minase_moves = record["moves"]
        self.minase_notes = record["notes"]
        self.graph = graph
        self.saved_dir = ctx.args.fmcs_dir / "runs" / pid
        self.header, self.title, self.problem_line = problem_file(self.saved_dir / "p.fmi")

    # ---- 局面 ----
    def board(self, moves):
        return parse_board(self.ctx.sfen(self.sfen, moves))

    def legal(self, moves):
        return self.ctx.legal(self.sfen, moves)

    def identities(self, moves):
        return [identity(self.ctx.sfen(self.sfen, moves[:k])) for k in range(len(moves) + 1)]

    def usi_of_dump(self, prefix, dump):
        board = self.board(prefix)
        found = [m for m in self.legal(prefix) if dump_form(m, board) == dump]
        if len(found) != 1:
            raise ValueError(f"{self.id}: グラフの着手 {dump} を合法手に対応づけられない")
        return found[0]

    def tokens(self, moves):
        """USIの着手列を、fmcsの手順指定の表記にする。"""
        return [usi_to_token(mv, self.board(moves[:k]), self.legal(moves[:k])) for k, mv in enumerate(moves)]

    # ---- fmcsの着手の解決 ----
    def resolve_line(self, tokens):
        """fmcsの手順をUSIにする。返り値は（USIの着手列, 各着手の移動先）。特定できない着手は ValueError。"""
        moves, dests, prev = [], [], None
        for t in tokens:
            board, legal = self.board(moves), self.legal(moves)
            usi, dest, piece = token_to_usi(t, prev, board, legal)
            pc = board.get(split_move(usi)[0])
            if usi not in legal or pc is None or FM_PIECE.get(piece) != (pc[0], pc[2]):
                raise ValueError(f"{len(moves) + 1}手目 {t} を合法手に対応づけられない")
            moves.append(usi); dests.append(dest); prev = dest
        return moves, dests

    def resolve_at(self, ply, token):
        """fmcsの本手順を ply 手進めた局面での着手の表記をUSIにする。合法手でなければ ValueError。"""
        prefix = self.fm_main[:ply]
        board, legal = self.board(prefix), self.legal(prefix)
        usi, _dest, piece = token_to_usi(token, self.fm_dests[ply - 1] if ply else None, board, legal)
        pc = board.get(split_move(usi)[0])
        if usi not in legal or pc is None or FM_PIECE.get(piece) != (pc[0], pc[2]):
            raise ValueError(f"{token} は合法手でない")
        return usi

    # ---- fmcsの実行 ----
    def run(self, name, moves=(), options=("/L1000",)):
        a = self.ctx.args
        with self.ctx.lock:
            lock = self.ctx.run_locks[name]
        with lock:   # 同じ名前の実行を、複数のスレッドが同時に始めないようにする。
            return run_fmcs(a.work / "fmcs_runs" / name, self.ctx.exe, a.wineprefix, self.header, self.title,
                            self.problem_line, self.tokens(list(moves)), options, a.limit_min, self.ctx.launcher)

    def trace(self, name, moves, extra=1):
        """moves を手順指定して、その先 extra 手までのトレースを取る。返り値は木の根（出力がなければ None）。"""
        out = self.run(name, moves, ("/L1000", f"/T{len(moves) + extra}"))
        if out is None:
            return None
        text = out.read_bytes().decode("cp932")
        if "トレース終了" not in text:
            return None
        root = {"tok": None, "children": []}
        stack = [root]
        for m in re.finditer(r"^\s*(\d+): (.+?)\s*$", text, re.M):
            depth = int(m.group(1))
            del stack[depth:]
            node = {"tok": m.group(2), "children": []}
            stack[-1]["children"].append(node); stack.append(node)
        return root

    def walk_trace(self, root, moves):
        """トレースの木を、USIの着手列に沿ってたどる。たどれなければ None。"""
        node, prev = root, None
        for k, mv in enumerate(moves):
            board, legal = self.board(moves[:k]), self.legal(moves[:k])
            found = None
            for child in node["children"]:
                try:
                    usi, dest, _ = token_to_usi(child["tok"], prev, board, legal)
                except ValueError:
                    continue
                if usi == mv:
                    found = (child, dest)
            if found is None:
                return None, None
            node, prev = found
        return node, prev

    def generated(self, name, moves):
        """fmcsが moves の後の局面で生成する手（USI）の集合。トレースを読めなければ None。"""
        root = self.trace(name, moves)
        if root is None:
            return None
        node, prev = self.walk_trace(root, moves)
        if node is None:
            return None
        board, legal = self.board(moves), self.legal(moves)
        out = set()
        for child in node["children"]:
            try:
                out.add(token_to_usi(child["tok"], prev, board, legal)[0])
            except ValueError:
                out.add("?" + child["tok"])
        return out

    def accepts_line(self, name, line):
        """fmcsが手順 line の全手を生成し、最後の着手の後を詰みと判定するか（トレースで確かめる）。"""
        root = self.trace(name, line)
        if root is None:
            return "トレースを読めない"
        node, _ = self.walk_trace(root, line)
        if node is None:
            return "fmcsが生成しない手を含む"
        return "詰み" if any("詰" in c["tok"] for c in node["children"]) else "詰みの印がない"

    # ---- グラフ ----
    def walk_graph(self, moves):
        """着手列をグラフの辺でたどる。返り値は（節点の列, 書き出しの表記の着手列, 辺でなかった手数またはNone）。"""
        g, node, nodes, dumps = self.graph, self.graph.root, [self.graph.root], []
        for k, mv in enumerate(moves):
            d = dump_form(mv, self.board(moves[:k]))
            nxt = next((to for _, m, to in g.edges[node] if m == d), None)
            if nxt is None:
                return nodes, dumps, k
            nodes.append(nxt); dumps.append(d); node = nxt
        return nodes, dumps, None


def merge_table(graph, path):
    """各節点から最善の手だけで届く、経路 path 上の節点の最小の手数（届かなければ None）。"""
    on_path = {n: j for j, n in enumerate(path)}
    merge = [None] * len(graph.remaining)
    for n in sorted(range(len(graph.remaining)), key=lambda n: graph.remaining[n]):
        if n in on_path:
            merge[n] = on_path[n]
        else:
            best = [merge[to] for _, _, to in graph.edges[n] if merge[to] is not None]
            merge[n] = min(best) if best else None
    return merge


def graph_notes(graph, path, dumps):
    """経路（本手順）に対する注記を、設計書「注記の種類」「合流の判定」の定義でグラフから求める。"""
    n_plies, merge, out = len(dumps), merge_table(graph, path), []
    for p in range(n_plies):
        remaining, attacker = n_plies - p, p % 2 == 0
        for _order, mv, to in sorted(graph.edges[path[p]]):
            if mv == dumps[p]:
                continue
            if attacker:
                kind = "final_move_cook" if remaining == 1 else ("cook" if merge[to] is None else "non_limiting")
            else:
                kind = "final_reply_variation" if remaining == 2 else "variation"
            out.append({"kind": kind, "ply": p, "move": mv,
                        "merge": None if kind == "final_move_cook" else merge[to], "to": to})
    return out


def minase_class(note):
    kind = note["kind"]
    if kind == "variation":
        return "variation_merge" if note["merge"] is not None else "variation"
    if kind == "final_reply_variation":
        return "final_reply_merge" if note["merge"] is not None else "final_reply"
    return kind


def fmcs_class(kinds, ply, n_plies):
    """同じ手に付いたfmcsの注記の種類の集合を、minaseの分類の語に読み替える。非限定を優先する。"""
    if ply % 2 == 0:
        if ply == n_plies - 1:
            return "final_move_cook"
        return "non_limiting" if "非限定" in kinds else "cook"
    if ply == n_plies - 2:
        return "final_reply_merge" if "非限定" in kinds else "final_reply"
    return "variation_merge" if "非限定" in kinds else "variation"


def from_to(dump):
    frm, _mid, to, promote = split_move(dump)
    return frm, to, promote


def sha256(path):
    with open(path, "rb") as f:
        return hashlib.file_digest(f, "sha256").hexdigest()


# ---------------------------------------------------------------------------
# 入力の同定

def identify(args, ids):
    runs = sorted(p.name for p in (args.fmcs_dir / "runs").iterdir() if (p / "out.fmo").exists())
    lines = Counter()
    for name in runs:
        text = (args.fmcs_dir / "runs" / name / "out.fmo").read_bytes().decode("cp932")
        for kind in EXPECTED_NOTE_LINES:
            lines[kind] += len(re.findall(rf"^{kind}[：〔]", text, re.M))
    got = {"runs": len(runs), "note_lines": dict(lines), "exe_sha256": sha256(args.fmcs_dir / "bin" / "fmcs.exe")}
    want = {"runs": EXPECTED_RUNS, "note_lines": EXPECTED_NOTE_LINES, "exe_sha256": EXPECTED_EXE_SHA256}
    if got != want or not set(ids) <= set(runs):
        raise SystemExit(f"fmcsの保存済みの出力が測定記録の規模と合わない: {got} != {want}")
    return got


# ---------------------------------------------------------------------------
# 手順1、2: fmcsの出力の読み込み

def load_fmcs(p):
    """保存済みの出力を読み、使う出力（保存または再実行）と、fmcsが検討を終えたかどうかを決める。"""
    saved = parse_fmo(p.saved_dir / "out.fmo")
    screen = screen_text(p.saved_dir / "screen.raw.log")
    p.fm, p.fm_source, p.partial = saved, "saved", None
    if saved.status == "timeout":
        p.partial = "時間切れ"
    elif saved.status != "complete":
        raise SystemExit(f"{p.id}: fmcsの出力の状態を読めない（{saved.status}）")
    elif "枝分れの多過ぎた分を無視" in screen:
        p.partial = "fmcsが詰手順の枝分かれの多すぎた分を無視した"
    elif "余詰の有無を確認します" not in screen:
        # 解の数が /L2 の上限に達していて余詰の検索が始まらなかった実行。/L1000 で実行し直す。
        out = p.run(f"rerun_L1000/{p.id}")
        again = parse_fmo(out) if out else None
        again_screen = screen_text(out.parent / "screen.raw.log") if out else ""
        if (again and again.status == "complete" and "余詰の有無を確認します" in again_screen
                and "枝分れの多過ぎた分を無視" not in again_screen):
            p.fm, p.fm_source = again, "rerun_L1000"
        else:
            p.partial = "余詰の検索が始まらず（/L2の上限）、/L1000の再実行も検討を終えなかった"
    if p.fm.declared != len(p.fm.main):
        # 指定手数より短い早詰。fmcsは余詰の検索を行わない（調査メモ「余詰の検索の範囲」）。
        p.partial = p.partial or "早詰（余詰の検索を行わない）"
    # 開始図の同定。
    fb, sb = diagram_to_board(p.fm.start_diagram), parse_board(p.sfen)
    if set(fb) != set(sb) or any(FM_PIECE.get(pc) != (sb[sq][0], sb[sq][2]) or dfd == sb[sq][1]
                                 for sq, (pc, dfd) in fb.items()):
        raise SystemExit(f"{p.id}: fmcsの開始図が問題のSFENと合わない")
    # 手順1: 本手順の着手を合法手と突き合わせる。
    p.unknown_notation = []
    try:
        p.fm_main, p.fm_dests = p.resolve_line(p.fm.main)
    except ValueError as e:
        p.fm_main, p.unknown_notation = None, [f"本手順: {e}"]
        return
    if not p.ctx.state(p.sfen, p.fm_main).startswith("win "):
        raise SystemExit(f"{p.id}: fmcsの本手順がminaseの審判で攻め方の勝ちにならない")
    # 注記の着手。
    n = len(p.fm_main)
    p.fm_notes = defaultdict(list)     # (分岐までの手数, 書き出しの表記の着手) → 注記の種類
    p.fm_merge = defaultdict(list)     # 同じキー → 非限定の注記が示す合流の手数
    p.fm_bad_notes = []
    for note in p.fm.notes:
        ply = (note.move_no or (n if note.kind == "最終手余詰" else n - 1)) - 1
        try:
            usi = p.resolve_at(ply, note.token)
        except ValueError as e:
            p.fm_bad_notes.append((ply, note, str(e)))
            p.unknown_notation.append(f"注記 {note.raw}: {e}")
            continue
        key = (ply, dump_form(usi, p.board(p.fm_main[:ply])))
        p.fm_notes[key].append(note.kind)
        if note.kind == "非限定" and note.until:
            p.fm_merge[key].append(note.until + 1)
    # 時間切れの出力に付いた余詰の手順（全文）は、最初に分かれる手の余詰として読む。
    p.fm_extra = {}
    if saved.status == "timeout":
        for tokens in p.fm.extra_lines:
            line, _ = p.resolve_line(tokens)
            ply = next(k for k in range(len(line)) if line[k] != p.fm_main[k])
            key = (ply, dump_form(line[ply], p.board(line[:ply])))
            p.fm_notes[key].append("余詰")
            p.fm_extra[key] = line


# ---------------------------------------------------------------------------
# 手順3、4: 本手順

def compare_main(p):
    n = len(p.minase_moves)
    if len(p.fm_main) != n:
        raise SystemExit(f"{p.id}: 詰手数が違う（minase {n}、fmcs {len(p.fm_main)}）")
    mi, fi = p.identities(p.minase_moves), p.identities(p.fm_main)
    p.same_main = mi == fi
    p.first_diff = next((k for k in range(1, n + 1) if mi[k] != fi[k]), None)
    p.same_finish = mi[-1] == fi[-1]
    p.minase_score = finish_score(p.ctx.sfen(p.sfen, p.minase_moves), True)
    p.fmcs_score = finish_score(p.ctx.sfen(p.sfen, p.fm_main), True)
    p.path, p.dumps, p.not_edge = p.walk_graph(p.fm_main)


def main_line_case(p, rows):
    """手順3の場合分け。返り値は（区分, 分類, 理由）。"""
    if p.same_main:
        return "same", "", ""
    if not p.fm.main_confirmed:
        return ("fmcs_unselected", "対象外",
                "fmcsが早詰の確認と本手順の選択を終える前に時間切れになった（出力は最初に見つけた手順）")
    if p.same_finish:
        return "1_same_finish", EXPLAINED, "同じ詰上がりの図に至る"
    mk, fk = score_key(p.minase_score), score_key(p.fmcs_score)
    if mk == fk:
        return "1_tie", EXPLAINED, "詰上がりの4つの値が同点で、同点のときの順だけが違う"
    ply = p.first_diff - 1
    key = (ply, dump_form(p.minase_moves[ply], p.board(p.fm_main[:ply])))
    row = next((r for r in rows if (r["ply"], r["move"]) == key), None)
    if mk < fk:
        if row and row["fmcs"]:
            return ("2_branch_noted", EXPLAINED,
                    f"minaseの本手順が4つの値で先になり、分岐の手（{ply + 1}手目）がfmcsの出力に注記として現れている")
        if row and row["class"] == EXPLAINED:
            return "3_branch_absent", EXPLAINED, f"分岐の手（{ply + 1}手目）がfmcsの出力に現れない理由: {row['reason']}"
        if row and row["class"] == "対象外":
            return ("fmcs_partial", "対象外",
                    f"分岐の手（{ply + 1}手目）がfmcsの出力にないが、fmcsが検討を終えていない（{p.partial}）")
        why = row["reason"] if row else "分岐の手がminaseのグラフの辺でない"
        return "unexplained", UNEXPLAINED, f"分岐の手（{ply + 1}手目）がfmcsの出力に現れない。{why}"
    if p.not_edge is not None:
        return ("unexplained", UNEXPLAINED,
                f"fmcsの本手順が4つの値で先になるが、{p.not_edge + 1}手目がminaseの最善手順のグラフの辺でない")
    return "unexplained", UNEXPLAINED, "fmcsの本手順が4つの値で先になり、minaseのグラフの経路でもある"


# ---------------------------------------------------------------------------
# 手順5: 注記の比較

def compare_notes(p):
    n = len(p.fm_main)
    minase = {(x["ply"], x["move"]): x for x in graph_notes(p.graph, p.path, p.dumps)}
    rows = []
    for key in sorted(set(minase) | set(p.fm_notes)):
        ply, move = key
        m = minase.get(key)
        f = p.fm_notes.get(key)
        rows.append({"id": p.id, "ply": ply, "move": move, "minase": minase_class(m) if m else None,
                     "fmcs": fmcs_class(set(f), ply, n) if f else None, "fmcs_kinds": sorted(set(f)) if f else [],
                     "merge": m["merge"] if m else None, "to": m["to"] if m else None})
    for ply, note, why in p.fm_bad_notes:
        rows.append({"id": p.id, "ply": ply, "move": note.token, "minase": None, "fmcs": "unresolved",
                     "fmcs_kinds": [note.kind], "merge": None, "to": None, "bad": why})
    return rows


# ---------------------------------------------------------------------------
# 手順6〜10: 食い違いの分類

def path_after(p, row, prefer_merge):
    """分岐の手の後の、minaseのグラフ上の手順1本（USI）。合流するなら最も早い合流点まで行って本手順をたどる。"""
    g, merge = p.graph, merge_table(p.graph, p.path)
    on_path = {node: j for j, node in enumerate(p.path)}
    line = p.fm_main[:row["ply"]] + [p.usi_of_dump(p.fm_main[:row["ply"]], row["move"])]
    node = row["to"]
    while g.edges[node] and node not in on_path:
        edges = [e for e in g.edges[node] if merge[e[2]] == merge[node]] if prefer_merge else g.edges[node]
        _order, mv, to = min(edges)
        line.append(p.usi_of_dump(line, mv)); node = to
    if node in on_path:
        line += p.fm_main[on_path[node]:]
    return line


def via_only(p, row):
    """分岐の手と、その後のある最善の手順が、fmcsの本手順と移動元、移動先、成否のすべてで一致するか。"""
    ply = row["ply"]
    if from_to(row["move"]) != from_to(p.dumps[ply]):
        return False
    n = len(p.dumps)

    def dfs(node, k):
        return k == n or any(from_to(mv) == from_to(p.dumps[k]) and dfs(to, k + 1)
                             for _, mv, to in p.graph.edges[node])
    return dfs(row["to"], ply + 1)


def tag(row):
    return f"{row['id']}_{row['ply']}_{row['move'].replace('+', 'p')}"


def prefix_run(p, ply, usi):
    """fmcsの本手順の先頭 ply 手だけを手順指定して検討させ、その出力での着手 usi の扱いを返す。"""
    out = p.run(f"prefix/{p.id}_{ply}", p.fm_main[:ply])
    forced = parse_fmo(out) if out else None
    if not forced or not forced.main:
        return "調べられなかった（不詰または出力なし）"
    try:
        line, dests = p.resolve_line(forced.main)
    except ValueError:
        return "調べられなかった（手順を読めない）"
    if line[:ply] != p.fm_main[:ply] or len(line) != len(p.fm_main):
        return "調べられなかった（指定と違う手順）"
    if line[ply] == usi:
        return "本手順に選んだ"
    board, legal = p.board(line[:ply]), p.legal(line[:ply])
    kinds = set()
    for note in forced.notes:
        if note.move_no == ply + 1:
            try:
                if token_to_usi(note.token, dests[ply - 1] if ply else None, board, legal)[0] == usi:
                    kinds.add(note.kind)
            except ValueError:
                pass
    return "注記した（" + "＋".join(sorted(kinds)) + "）" if kinds else "注記しなかった"


def classify_minase_only(p, row):
    ply = row["ply"]
    prefix = p.fm_main[:ply]
    usi = p.usi_of_dump(prefix, row["move"])
    board, legal = p.board(prefix), p.legal(prefix)
    frm, mid, to, promote = split_move(usi)
    kind, _black, promoted = board[frm]
    attacker, remaining = ply % 2 == 0, len(p.fm_main) - ply
    generated = p.generated(f"trace/{p.id}_{ply}", prefix)
    if generated is None:
        return INSUFFICIENT, "fmcsのトレースを読めず、fmcsがこの手を生成するかを確かめられない", "fmcs /EMOVES /T"
    method = f"fmcsを{ply}手目まで手順指定してトレース（/T{ply + 1}）を取り、生成する手を確かめた"
    if usi not in generated:
        if frm == to and (mid is None or mid not in board):
            return EXPLAINED, R_JITTO, method + "。この手はじっとで、fmcsは生成しない"
        if (kind in NO_DECLINE and not promoted and not promote and usi + "+" in legal
                and frm not in deferred_squares(p.ctx.sfen(p.sfen, prefix)) and usi + "+" in generated):
            return (EXPLAINED, R_DECLINE,
                    method + "。8種の駒の成れる移動の不成で、成り権の保留がなく、fmcsは不成を生成せず成る手を生成する")
        if ((kind, promoted) in (("n", False), ("o", True)) and mid in board and to in board and frm != to
                and board[mid][0] in "pi" and not board[mid][2]
                and (board[to][0], board[to][2]) in (("n", False), ("o", True))):
            return (EXPLAINED, R_TSUKEGUI,
                    method + "。獅子が経由升で歩兵または仲人を取って相手の獅子を取る手で、minaseの審判では合法、fmcsは生成しない")
        return UNEXPLAINED, "fmcsがこの手を生成しない。" + R_UNKNOWN, method
    if attacker and remaining == 1:
        return (UNEXPLAINED, "fmcsはこの最終手を生成するが、最終手余詰に出力していない。" + R_UNKNOWN, method)
    if attacker and via_only(p, row):
        return (EXPLAINED, R_VIA,
                method + "。この手はfmcsが生成する。minaseのグラフで、この手の後に、動かす駒、移動元、移動先、成否が"
                "fmcsの本手順（余詰の検索の前に集められる）と全手で一致する最善の手順があることを確かめた")
    # fmcsにこの手までを手順指定して解かせる。
    want = prefix + [usi]
    out = p.run(f"forced/{tag(row)}", want)
    forced = parse_fmo(out) if out else None
    agree = False
    if forced and forced.main and len(forced.main) == len(p.fm_main):
        try:
            line, dests = p.resolve_line(forced.main)
        except ValueError:
            line = None
        if line and line[:len(want)] == want:
            agree = True
        elif line and line[:ply] == prefix:
            # 経由升だけが違う手も手順指定に合うので、fmcsが別の手を本手順に選ぶことがある。注記を見る。
            for note in forced.notes:
                if note.move_no == ply + 1 and note.kind in ("余詰", "非限定", "変化"):
                    try:
                        if token_to_usi(note.token, dests[ply - 1] if ply else None, board, legal)[0] == usi:
                            agree = True
                    except ValueError:
                        pass
    how = f"{method}（この手はfmcsが生成する）。fmcsにこの手まで（{ply + 1}手）を手順指定して解かせた"
    if agree:
        side = "" if attacker else "（受け方の応手として同手数）"
        row["prefix_run"] = prefix_run(p, ply, usi)
        return (UNEXPLAINED, R_OMITTED, f"{how}。fmcsは同じ{len(p.fm_main)}手の詰みを返した{side}。"
                f"fmcsの本手順の{ply}手目までだけを手順指定した実行では、fmcsはこの手を{row['prefix_run']}")
    verdict = p.accepts_line(f"accept/{tag(row)}", path_after(p, row, row["merge"] is not None))
    result = "不詰" if forced and not forced.main else "この手を通る同手数の手順を返さなかった"
    if verdict == "詰み":
        return (UNEXPLAINED, R_OMITTED_LINE,
                f"{how}。fmcsは{result}（fmcsの手順指定は、fmcs自身の本手順の途中までを指定しても不詰を返すことがある）。"
                "minaseの手順の全手を手順指定してトレースを取ると、fmcsは全手を生成し、最後を詰みと判定した")
    return (UNEXPLAINED, f"fmcsは手順指定で{result}。minaseの手順の全手を指定したトレースは「{verdict}」。" + R_UNKNOWN, how)


def classify_mismatch(p, row):
    """双方に注記があり、種類が違う。"""
    if row["minase"] in ("non_limiting", "variation_merge", "final_reply_merge") and row["fmcs"] in (
            "cook", "variation", "final_reply"):
        line = path_after(p, row, True)
        verdict = p.accepts_line(f"accept/{tag(row)}", line)
        final_same = identity(p.ctx.sfen(p.sfen, line)) == identity(p.ctx.sfen(p.sfen, p.fm_main))
        how = (f"minaseのグラフから、この手の後に{row['merge']}手の時点でfmcsの本手順上の局面に合流して本手順をたどる手順を"
               "作り、全手をfmcsに手順指定してトレースを取った")
        if verdict == "詰み" and final_same:
            ply = row["ply"]
            row["prefix_run_merge"] = prefix_run(p, ply, p.usi_of_dump(p.fm_main[:ply], row["move"]))
            return (UNEXPLAINED, R_MERGE, how + "。fmcsは全手を生成し、最後を詰みと判定した。詰上がりはfmcsの本手順と同じ図である。"
                    f"fmcsの本手順の{ply}手目までだけを手順指定した実行では、fmcsはこの手を{row['prefix_run_merge']}")
        return UNEXPLAINED, f"minaseは合流とするが、合流する手順のfmcsでの確認は「{verdict}」。" + R_UNKNOWN, how
    return UNEXPLAINED, "注記の種類が違う。" + R_UNKNOWN, "注記の比較だけ"


def classify_fmcs_only(p, row):
    ply, n = row["ply"], len(p.fm_main)
    if row["fmcs"] == "unresolved":
        # 同じ手数の、minaseの別の最善の局面に、移動元と移動先が同じ着手があるかを調べる。
        m = TOKEN.match(row["move"])
        level = {p.graph.root}
        for _ in range(ply):
            level = {to for node in level for _, _, to in p.graph.edges[node]}
        elsewhere = False
        if m and m.group("from") and len(m.group("first")) == 2:
            want = (fm_square(m.group("from")), fm_square(m.group("second") or m.group("first")))
            elsewhere = any(from_to(mv)[:2] == want for node in level for _, mv, _ in p.graph.edges[node])
        extra = ("。minaseのグラフでは、同じ手数の別の最善の局面（fmcsの本手順上にない局面）に、移動元と移動先が同じ最善の手がある"
                 if elsewhere else "")
        return (UNEXPLAINED, R_NOTE_ILLEGAL,
                "fmcsの本手順をminaseの審判で再生した局面（詰上がりの図はfmcsの出力と一致）の合法手の一覧に、この着手がない" + extra)
    prefix = p.fm_main[:ply]
    usi = p.usi_of_dump(prefix, row["move"])
    counts = p.graph.counts[p.path[ply]]
    claim = (f"minaseでは合法手だが最善の手でない（この局面の、同手数では詰まない手 {counts['not_same_length']}件、"
             f"短い変化 {counts['shorter']}件、最後の応手で王手を放置するもの {counts['final_unescaping']}件）")
    out = p.run(f"forced/{tag(row)}", prefix + [usi])
    forced = parse_fmo(out) if out else None
    how = f"minaseのグラフと審判。fmcsにこの手まで（{ply + 1}手）を手順指定して解かせた"
    if forced and forced.main and len(forced.main) < n and ply % 2 == 1:
        return (UNEXPLAINED, f"fmcsだけが注記する。{claim}。fmcsも、この応手を手順指定すると本手順より短い{len(forced.main)}手の詰みを返す"
                "（fmcsの注記は、最善の応手でない手を含む手順に付いている。手順6〜8の理由に当たらない）", how)
    result = ("出力なし" if forced is None else "不詰" if not forced.main else f"{len(forced.main)}手の詰み")
    return UNEXPLAINED, f"fmcsだけが注記する。{claim}。" + R_UNKNOWN, f"{how}。fmcsの結果は{result}"


def classify(p, row):
    if row["minase"] == row["fmcs"]:
        row["class"], row["reason"], row["method"] = "一致", "", ""
        return row
    if row["fmcs"] is None and p.partial:
        row["class"], row["reason"], row["method"] = (
            "対象外", f"fmcsが検討を終えていない（{p.partial}）ので、fmcsが出力した注記だけを比べる", "")
        return row
    if row["fmcs"] is None:
        result = classify_minase_only(p, row)
    elif row["minase"] is None:
        result = classify_fmcs_only(p, row)
    else:
        result = classify_mismatch(p, row)
    row["class"], row["reason"], row["method"] = result
    return row


# ---------------------------------------------------------------------------

NOTE_NAMES = {
    "cook": "余詰", "non_limiting": "非限定", "final_move_cook": "最終手余詰", "variation": "変化（合流しない）",
    "variation_merge": "変化（合流する）", "final_reply": "最終手前変化（合流しない）",
    "final_reply_merge": "最終手前変化（合流する）", "unresolved": "着手を特定できない注記", None: "なし",
}


def main():
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("--minase-json", type=Path, required=True, help="検討の結果（records[] を持つJSON）")
    ap.add_argument("--problems", type=Path, required=True, help="問題の局面のCSV（id、sfen、noted_unsolvable）")
    ap.add_argument("--fmcs-dir", type=Path, required=True, help="fmcsの測定ディレクトリ（runs/ と bin/fmcs.exe）")
    ap.add_argument("--graphs", type=Path, required=True, help="dump_graphs.py が書いたグラフのディレクトリ")
    ap.add_argument("--engine", type=Path, required=True, help="審判に使うminaseの実行ファイル")
    ap.add_argument("--eval-file", type=Path, required=True)
    ap.add_argument("--wineprefix", type=Path, required=True, help="fmcsの再実行に使うwineの環境（書き込まれる）")
    ap.add_argument("--work", type=Path, required=True, help="中間ファイルを書くディレクトリ")
    ap.add_argument("--out", type=Path, required=True, help="summary.json などを書くディレクトリ")
    ap.add_argument("--launcher", default="compute taskset -c 8-19", help="fmcsの起動の前に付けるコマンド")
    ap.add_argument("--jobs", type=int, default=8, help="同時に動かすfmcsの数")
    ap.add_argument("--limit-min", type=int, default=5, help="fmcsの制限時間（分）")
    args = ap.parse_args()
    args.work.mkdir(parents=True, exist_ok=True)
    args.out.mkdir(parents=True, exist_ok=True)

    with args.problems.open(encoding="utf-8", newline="") as f:
        sfens = {r["id"]: r["sfen"] for r in csv.DictReader(f)
                 if r["noted_unsolvable"] == "False" and r["id"] != "kh01"}
    records = json.loads(args.minase_json.read_text(encoding="utf-8"))["records"]
    done = [r for r in records if r["notes_summary"]["status"] == "complete"
            and r["notes_summary"]["selection"] == "selected"]
    if {r["id"] for r in records} != set(sfens):
        raise SystemExit("検討の結果の問題が条件Mの121問と合わない")
    identified = identify(args, sfens)

    ctx = Ctx(args)
    problems = [Problem(ctx, r["id"], sfens[r["id"]], r, load_graph(args.graphs / f"{r['id']}.txt")) for r in done]
    with ThreadPoolExecutor(args.jobs) as pool:
        list(pool.map(load_fmcs, problems))
    usable = [p for p in problems if p.fm_main is not None]
    for p in usable:
        compare_main(p)

    all_rows, main_rows = [], []
    for p in usable:
        p.rows = compare_notes(p) if p.not_edge is None else []
    with ThreadPoolExecutor(args.jobs) as pool:
        for p in usable:
            p.rows = list(pool.map(lambda row, p=p: classify(p, row), p.rows))
    for p in usable:
        case, cls, reason = main_line_case(p, p.rows)
        main_rows.append({"id": p.id, "plies": len(p.fm_main), "fmcs_output": p.fm_source,
                          "fmcs_examination": "部分（" + p.partial + "）" if p.partial else "完了",
                          "same_main_line": p.same_main, "first_difference_ply": p.first_diff or "",
                          "minase_finish": " ".join(map(str, p.minase_score)),
                          "fmcs_finish": " ".join(map(str, p.fmcs_score)),
                          "fmcs_line_is_graph_path": p.not_edge is None, "case": case, "class": cls, "reason": reason})
        all_rows += p.rows
    ctx.ref.close()

    # ---- 出力 ----
    reference = {p.id: "共通" if p.same_main else "fmcs" for p in usable}
    disc = [r for r in all_rows if r["class"] not in ("一致", "対象外")]
    with (args.out / "discrepancies.csv").open("w", encoding="utf-8", newline="") as f:
        w = csv.writer(f)
        w.writerow(["id", "reference_line", "ply", "move", "minase_note", "fmcs_note", "class", "reason", "method"])
        for r in disc:
            fm_note = "＋".join(r["fmcs_kinds"]) if r["fmcs_kinds"] else "なし"
            merge = f"、{r['merge']}手で合流" if r["merge"] is not None else ""
            w.writerow([r["id"], reference[r["id"]], r["ply"], r["move"], NOTE_NAMES[r["minase"]] + merge, fm_note,
                        r["class"], r["reason"], r["method"]])
    with (args.out / "main_lines.csv").open("w", encoding="utf-8", newline="") as f:
        w = csv.DictWriter(f, fieldnames=list(main_rows[0]))
        w.writeheader(); w.writerows(main_rows)

    matrix = Counter((NOTE_NAMES[r["minase"]], NOTE_NAMES[r["fmcs"]], r["class"]) for r in all_rows)
    by_kind = defaultdict(Counter)
    for r in all_rows:
        by_kind[NOTE_NAMES[r["minase"] or r["fmcs"]]]["一致" if r["class"] == "一致" else
                                                     ("対象外" if r["class"] == "対象外" else "食い違い")] += 1
    merge_ply = Counter()
    for p in usable:
        for r in p.rows:
            fm_merge = p.fm_merge.get((r["ply"], r["move"]))
            if fm_merge and r["merge"] is not None:
                merge_ply["同じ" if min(fm_merge) == r["merge"] else
                          ("fmcsが遅い" if min(fm_merge) > r["merge"] else "fmcsが早い")] += 1
    prefix_runs = Counter(re.sub(r"（.*", "", r["prefix_run"]) for r in disc if "prefix_run" in r)
    prefix_merge = Counter(r["prefix_run_merge"] for r in disc if "prefix_run_merge" in r)
    classes = Counter(r["class"] for r in disc)
    reasons = defaultdict(Counter)
    for r in disc:
        reasons[r["class"]][r["reason"]] += 1
    main_cases = Counter((m["case"], m["class"]) for m in main_rows if not m["same_main_line"])
    summary = {
        "inputs": {"minase_json": str(args.minase_json), "minase_json_sha256": sha256(args.minase_json),
                   "problems_sha256": sha256(args.problems), "fmcs_saved_outputs": identified},
        "problems": {"condition_m": len(sfens), "minase_complete": len(done), "compared": len(usable)},
        "fmcs": {
            "examination_complete": sum(not p.partial for p in problems),
            "timeout": sorted(p.id for p in problems if p.partial == "時間切れ"),
            "partial_other": {p.id: p.partial for p in problems if p.partial and p.partial != "時間切れ"},
            "rerun_with_L1000_used": sorted(p.id for p in problems if p.fm_source != "saved"),
        },
        "notation_unknown": {
            "problems_main_line": sorted(p.id for p in problems if p.fm_main is None),
            "problems_notes_only": sorted(p.id for p in usable if p.unknown_notation),
            "notes": sum(len(p.fm_bad_notes) for p in usable),
        },
        "main_line": {
            "same": sum(p.same_main for p in usable), "different": sum(not p.same_main for p in usable),
            "different_by_case": [{"case": c, "class": k, "count": v} for (c, k), v in sorted(main_cases.items())],
            "case_3_reasons": dict(Counter(m["reason"].split(": ", 1)[1] for m in main_rows
                                           if m["case"] == "3_branch_absent")),
            "fmcs_line_not_graph_path": sorted(p.id for p in usable if p.not_edge is not None),
        },
        "notes": {
            "by_kind": {k: dict(v) for k, v in sorted(by_kind.items())},
            "matrix": [{"minase": m, "fmcs": f, "class": c, "count": v} for (m, f, c), v in sorted(matrix.items())],
            "merge_ply_of_agreed_merging_notes": dict(merge_ply),
        },
        "discrepancies": {
            "total": len(disc), "explained": classes[EXPLAINED], "insufficient_evidence": classes[INSUFFICIENT],
            "unexplained": classes[UNEXPLAINED],
            "by_reason": {c: dict(v) for c, v in reasons.items()},
            # 未説明のうち「fmcsは手順指定で同手数の詰みを返す」ものについて、fmcsの本手順の分岐までの手だけを
            # 手順指定した実行で、fmcsがその手をどう扱ったか。
            "omitted_by_fmcs_in_prefix_only_run": dict(prefix_runs),
            # 未説明のうち合流の有無が違うものについて、同じ実行でfmcsがその手に付けた注記。
            "merge_mismatch_in_prefix_only_run": dict(prefix_merge),
        },
    }
    (args.out / "summary.json").write_text(json.dumps(summary, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")

    # 作業用（局面と手順を含む。リポジトリへは入れない）。
    details = []
    for p in usable:
        details.append({"id": p.id, "sfen": p.sfen, "minase_line": p.minase_moves, "fmcs_line": p.fm_main,
                        "fmcs_tokens": p.fm.main, "partial": p.partial, "source": p.fm_source,
                        "unknown_notation": p.unknown_notation,
                        "rows": [{k: v for k, v in r.items() if k != "to"} for r in p.rows if r["class"] != "一致"]})
    (args.work / "details.json").write_text(json.dumps(details, ensure_ascii=False, indent=1) + "\n", encoding="utf-8")
    print(json.dumps({"main_line": summary["main_line"], "discrepancies": summary["discrepancies"]},
                     ensure_ascii=False, indent=1))


if __name__ == "__main__":
    main()
