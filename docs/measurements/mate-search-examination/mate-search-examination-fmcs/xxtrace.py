"""fmcsの探索の記録（説明書にないオプション /XX301 が出力ファイルに書く）の読み込み。

/XX<16進> は fmcs.exe のオプション解析（逆コンパイル結果の FUN の 'X' の分岐）が受け付ける診断用の指定で、
ビット 0x001 が探索の記録の出力、0x100 が最初の詰みの後も記録を続けること、0x200 が余詰の検索の間も
記録を続けることを表す。記録は、節点に入る（深化）、子から戻る（復帰）、節点を出る（離脱）のたびに、
節点の行と、その子の一覧を書く。

    【深化 E】
      3: 53獅<35         (3,1) [∞,∞] 0 0000 4      節点: 手数、着手、(証明数,反証数)、しきい値、手数の内訳、フラグ
        4: 53同金<62     (1,1) 0 0000                子: 未解決
        6: 53同金<62     (0,∞) 6+3=9 0000            子: 詰みと決まっている（6手目までに加えて残り3手、通算9手）
        5: 31飛成<36     詰 C                        子: その着手で詰み（末端）

余詰の検索は、起点の手ごとに「★search_another_mate_sub()-2...」の行で始まる。
子を生成した直後の一覧で、深化も「詰 C」もなしに (0,∞) と手数が付いている子は、局面の表
（FUN_140004f50 が、局面の2本の鍵と手数で引く表）から詰みの結論を写された節点である。
"""
from __future__ import annotations

import re
from dataclasses import dataclass, field

STAR = "★search_another_mate_sub"
HEAD = re.compile(r"^【(深化|復帰|離脱) [CE]\d*】")
LINE = re.compile(r"^( *)(\d+): (\S+)\s+(.*)$")
STATE = re.compile(r"^\((\S+?),(\S+?)\)\s+(?:\[[^\]]*\]\s+)?(\S+)\s+([0-9a-f]{4})")


@dataclass
class Node:
    depth: int
    token: str
    proven: bool = False        # (0,∞): 詰み
    total: int | None = None    # 通算の手数
    terminal: bool = False      # その着手で詰み
    expanded: bool = False      # 深化した（子を生成した）
    born_proven: bool = False   # 初めて現れた時点で、深化なしに詰みと決まっていた（表から写された）
    children: dict = field(default_factory=dict)


def _update(node, rest, first):
    if rest.startswith("詰"):
        node.terminal = node.proven = True
        node.total = node.depth
        return
    m = STATE.match(rest)
    if not m:
        return
    pn, dn, length, flags = m.groups()
    node.proven = pn == "0" and dn == "∞"
    if "=" in length:
        node.total = int(length.split("=")[1])
    if int(flags, 16) & 0x8000 and node.proven:
        node.terminal = True
    if first and node.proven and not node.terminal:
        node.born_proven = True


def segments(path):
    """記録の中の、余詰の検索の起点ごとの区間を、（開始の行番号, 行の一覧）として順に返す。"""
    current = start = None
    with open(path, encoding="cp932", errors="replace") as f:
        for number, line in enumerate(f, 1):
            line = line.rstrip("\r\n")
            if line.startswith(STAR):
                if current:
                    yield start, current
                current, start = [], number
            elif current is not None:
                if HEAD.match(line) or LINE.match(line):
                    current.append(line)
                elif line.strip():
                    yield start, current
                    current = None
    if current:
        yield start, current


def build(lines):
    """区間の行から、起点の手を根とする木を作る。"""
    root, stack, node, kind = None, [], None, None
    for line in lines:
        if HEAD.match(line):
            kind = line[1:3]
            continue
        m = LINE.match(line)
        width = len(m.group(1)) + len(m.group(2))
        depth, token, rest = int(m.group(2)), m.group(3), m.group(4)
        if width <= 3:      # 節点の行
            if root is None:
                root = Node(depth, token)
                stack = [root]
            else:
                if depth < root.depth:
                    return root   # 起点より浅い節点に戻った
                del stack[max(depth - root.depth, 1):]
                if depth > root.depth:
                    parent = stack[-1]
                    if depth != parent.depth + 1:
                        raise ValueError(f"記録の手数が飛んでいる: {line}")
                    stack.append(parent.children.setdefault(token, Node(depth, token)))
            node = stack[-1]
            _update(node, rest, False)
            if kind == "深化":
                node.expanded = True
        elif node is not None:   # 子の行
            first = token not in node.children
            child = node.children.setdefault(token, Node(depth, token))
            _update(child, rest, first and not rest.startswith("詰"))
    return root


def complete_lines(node, n, limit=2000):
    """根から、詰みと決まった子だけをたどって、n 手目の詰みの末端に届く手順（着手の表記の列）の一覧。

    深化していない節点（表から結論を写された節点）の先はたどれない。件数は limit で打ち切る。
    """
    out = []

    def walk(cur, acc):
        if len(out) >= limit or not cur.proven or cur.total != n:
            return
        if cur.terminal:
            if cur.depth == n:
                out.append(acc)
            return
        for child in cur.children.values():
            walk(child, acc + [child.token])

    walk(node, [node.token])
    return out


def cut_nodes(node, n):
    """n 手で詰むと決まっているが、深化されず、末端でもない節点（表から結論を写された節点）の一覧。"""
    out = []

    def walk(cur, acc):
        if not cur.proven or cur.total != n:
            return
        if cur.terminal:
            return
        if not cur.expanded:
            out.append(acc)
            return
        for child in cur.children.values():
            walk(child, acc + [child.token])

    walk(node, [node.token])
    return out
