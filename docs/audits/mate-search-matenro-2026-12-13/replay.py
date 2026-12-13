#!/usr/bin/env python3
"""原典のHTMLから「摩天楼」の局面と作意を取り出す。

原典: https://www.asahi-net.or.jp/~xr9s-ymgc/tume/tumechu16.html (Shift_JIS)
原典には利用条件の表示がないので、局面と作意はリポジトリに含めず、
取得したHTMLをこのスクリプトで変換して使う。

使い方:
    replay.py PAGE sfen K        作意をK手進めた局面の拡張SFENを出す
    replay.py PAGE moves A B     作意のA+1手目からB手目までをUSIの着手で出す
"""

import re
import sys

BASE = {
    "ousan": "K", "gyoku": "K", "shishi": "N", "hon_ou": "Q", "zou": "E", "kin": "G",
    "gin": "S", "dou": "C", "hyou": "F", "yari": "L", "kirin": "O", "houou": "X",
    "tora": "T", "kaku": "B", "hensha": "A", "ryuu": "D", "mma": "H", "hisha": "R",
    "tate": "V", "yoko": "M", "hyoko": "P", "chuunin": "I",
}
PROMOTED = {
    "taishi2": "E", "kimbisha2": "G", "tate2": "S", "yoko2": "C", "choro2": "F",
    "hakku2": "L", "shishi2": "O", "hon_ou2": "X", "shika2": "T", "mma2": "B",
    "kujira2": "A", "washi2": "D", "taka2": "H", "ryuu2": "R", "ushi2": "V",
    "ino2": "M", "tokin2": "P", "zou2": "I",
}
PROMOTED_NAME = {letter: name for name, letter in PROMOTED.items()}


def load(path):
    with open(path, encoding="cp932", errors="ignore") as page:
        source = page.read()
    # shoki[x][y] は x が筋-1（x=0 が1筋）、y が段-1 で、先頭の「_」が受け方の駒を表す。
    files = {
        int(m[1]): re.findall(r"'(\w+)'", m[2])
        for m in re.finditer(r"shoki\[(\d+)\] = new Array\((.*?)\);", source)
    }
    moves = {int(m[1]): m[2] for m in re.finditer(r"^sk\[(\d+)\] = '(\w*)';", source, re.M)}
    return files, moves


def sfen(board, ply):
    rows = []
    for rank in range(12):
        row = ""
        empty = 0
        for file in range(11, -1, -1):
            code = board[file][rank]
            if code == "aki":
                empty += 1
                continue
            if empty:
                row += str(empty)
                empty = 0
            defender = code.startswith("_")
            name = code.lstrip("_")
            letter = "+" + PROMOTED[name] if name in PROMOTED else BASE[name]
            row += letter.lower() if defender else letter
        if empty:
            row += str(empty)
        rows.append(row)
    return "/".join(rows) + (" b" if ply % 2 == 0 else " w") + " - 1"


def usi(move):
    # sk の着手は「移動元の筋2桁、段2桁、移動先の筋2桁、段2桁」に、成る手なら N、続けて取った駒の名前が付く。
    source_file, source_rank = int(move[0:2]), int(move[2:4])
    target_file, target_rank = int(move[4:6]), int(move[6:8])
    promotion = "+" if move[8:9] == "N" else ""
    return f"{source_file}{chr(96 + source_rank)}{target_file}{chr(96 + target_rank)}{promotion}"


def position_after(files, moves, count):
    board = [files[file][:] for file in range(12)]
    for index in range(1, count + 1):
        move = moves[index]
        source = (int(move[0:2]) - 1, int(move[2:4]) - 1)
        target = (int(move[4:6]) - 1, int(move[6:8]) - 1)
        piece = board[source[0]][source[1]]
        if piece == "aki":
            raise ValueError(f"move {index}: empty origin")
        if move[8:9] == "N":
            prefix = "_" if piece.startswith("_") else ""
            piece = prefix + PROMOTED_NAME[BASE[piece.lstrip("_")]]
            captured = move[9:]
        else:
            captured = move[8:]
        occupant = board[target[0]][target[1]]
        if (occupant.lstrip("_") if captured else occupant) != (captured or "aki"):
            raise ValueError(f"move {index}: capture mismatch")
        if piece.startswith("_") != (index % 2 == 0):
            raise ValueError(f"move {index}: wrong side")
        board[source[0]][source[1]] = "aki"
        board[target[0]][target[1]] = piece
    return board


def main():
    files, moves = load(sys.argv[1])
    if sys.argv[2] == "sfen":
        count = int(sys.argv[3])
        print(sfen(position_after(files, moves, count), count))
    elif sys.argv[2] == "moves":
        first, last = int(sys.argv[3]), int(sys.argv[4])
        print(" ".join(usi(moves[index]) for index in range(first + 1, last + 1)))
    else:
        raise SystemExit(__doc__)


if __name__ == "__main__":
    main()
