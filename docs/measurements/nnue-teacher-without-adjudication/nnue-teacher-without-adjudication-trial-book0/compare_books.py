#!/usr/bin/env python3
"""3処理を外した生成器の本と、同じシードの第3世代の本を対局ごとに突き合わせる。

形式の定義は crates/minase/src/training/records.rs のモジュールのコメントにある。
対局は本の中の対局番号で対応させる。両方の本にある対局のうち、開始手順（探索せずに乱数で指した手）が
一致する対局を集合Aとし、第3世代の対局の最後の着手まで、着手と探索値の有無と探索値が一致するかを調べる。
第3世代で評価値による打ち切り（終局理由13）で終えた対局では、最後の項目は打ち切った局面であり着手を持たないので、
打ち切った局面の直前の着手までを比べることになる。
除外の印は、第3世代で王手の印だった項目を除き、同じであることを調べる。

  compare_books.py <候補の本> <第3世代の本> > compare.json
"""
import json
import sys
from pathlib import Path

import numpy as np

HEADER_LEN = 152
GAME_HEADER_LEN = 161
ITEM = np.dtype([("move", "<u2"), ("value", "<i2"), ("flags", "u1"), ("candidates", "<u2")])
NO_MOVE = 65535
NO_VALUE = 0x08
PLAYED_IS_BEST = 0x10
REASON_MASK = 0x07
CHECK = 4
ADJUDICATION = 13
REASONS = {0: "none", 1: "mate_band", 2: "tactical", 3: "repetition", 4: "check"}


def read_book(path):
    data = Path(path).read_bytes()
    if data[:4] != b"MNSD" or int.from_bytes(data[4:8], "little") != 3:
        raise RuntimeError(f"{path}: not MNSD version 3")
    header = dict(commit=data[40:80].decode(), seed=int.from_bytes(data[128:136], "little"),
                  nodes=int.from_bytes(data[120:128], "little"), rules=data[8:40].rstrip(b"\0").decode(),
                  network=data[80:112].hex())
    games = {}
    offset = HEADER_LEN
    for _ in range(int.from_bytes(data[136:144], "little")):
        game_header = data[offset:offset + GAME_HEADER_LEN]
        number = int.from_bytes(game_header[0:4], "little")
        n = int.from_bytes(game_header[10:14], "little")
        offset += GAME_HEADER_LEN
        items = np.frombuffer(data, dtype=ITEM, count=n, offset=offset)
        offset += n * ITEM.itemsize
        if items["candidates"].any():
            raise RuntimeError(f"{path}: game {number} has policy candidates")
        if items["move"][-1] != NO_MOVE or (items["move"][:-1] == NO_MOVE).any():
            raise RuntimeError(f"{path}: game {number} does not end with the only moveless item")
        games[number] = (game_header[5], game_header[6], items)
    if offset != len(data):
        raise RuntimeError(f"{path}: trailing bytes")
    return header, games


def opening_length(items):
    """探索せずに指した先頭の手（乱数の開始手順）の数。"""
    searched = (items["flags"][:-1] & PLAYED_IS_BEST) != 0
    return int(np.argmax(searched)) if searched.any() else len(items) - 1


def main():
    candidate_header, candidate = read_book(sys.argv[1])
    gen3_header, gen3 = read_book(sys.argv[2])
    for key in ("seed", "nodes", "rules", "network"):
        if candidate_header[key] != gen3_header[key]:
            raise RuntimeError(f"header {key} differs")
    report = dict(candidate_header=candidate_header, gen3_header=gen3_header,
                  candidate_games=len(candidate), gen3_games=len(gen3),
                  only_candidate=sorted(set(candidate) - set(gen3)), only_gen3=sorted(set(gen3) - set(candidate)))
    set_a = outside_a = 0
    mismatches = []
    compared_items = 0
    extra_plies = []
    continued_endings = {}
    check_became = {}
    for number in sorted(set(candidate) & set(gen3)):
        c_result, c_reason, c_items = candidate[number]
        g_result, g_reason, g_items = gen3[number]
        length = opening_length(g_items)
        if length != opening_length(c_items) or not np.array_equal(c_items["move"][:length], g_items["move"][:length]):
            outside_a += 1
            continue
        set_a += 1
        played = len(g_items) - 1
        if len(c_items) - 1 < played:
            mismatches.append(dict(game=number, kind="candidate_shorter"))
            continue
        c, g = c_items[:played], g_items[:played]
        compared_items += played
        moves = c["move"] == g["move"]
        valued = (c["flags"] & NO_VALUE) == (g["flags"] & NO_VALUE)
        values = c["value"] == g["value"]
        g_marks, c_marks = g["flags"] & REASON_MASK, c["flags"] & REASON_MASK
        marks = (g_marks == CHECK) | (g_marks == c_marks)
        for index in np.flatnonzero(g_marks == CHECK):
            name = REASONS[int(c_marks[index])]
            check_became[name] = check_became.get(name, 0) + 1
        bad = np.flatnonzero(~(moves & valued & values & marks))
        if bad.size:
            mismatches.append(dict(game=number, kind="item", first_index=int(bad[0]),
                                   moves=bool(moves.all()), values=bool((valued & values).all()), marks=bool(marks.all())))
            continue
        if g_reason == ADJUDICATION:
            extra_plies.append(len(c_items) - len(g_items))
            continued_endings[int(c_reason)] = continued_endings.get(int(c_reason), 0) + 1
        elif (c_result, c_reason, len(c_items)) != (g_result, g_reason, len(g_items)):
            mismatches.append(dict(game=number, kind="ending"))
    endings = {}
    marks = {}
    for _, reason, items in candidate.values():
        endings[int(reason)] = endings.get(int(reason), 0) + 1
        valued = items[(items["flags"] & NO_VALUE) == 0]
        for code, name in REASONS.items():
            marks[name] = marks.get(name, 0) + int(((valued["flags"] & REASON_MASK) == code).sum())
    extra = np.asarray(extra_plies)
    report.update(set_a=set_a, outside_a=outside_a, compared_items=compared_items,
                  adjudicated_games_continued=len(extra_plies),
                  continued_extra_plies=dict(mean=float(extra.mean()), median=float(np.median(extra)),
                                             p10=float(np.percentile(extra, 10)), p90=float(np.percentile(extra, 90))),
                  continued_endings=dict(sorted(continued_endings.items())),
                  mean_plies=dict(candidate=float(np.mean([len(i) - 1 for _, _, i in candidate.values()])),
                                  gen3=float(np.mean([len(i) - 1 for _, _, i in gen3.values()]))),
                  check_marks_in_gen3_became=check_became,
                  mismatches=mismatches, candidate_endings=dict(sorted(endings.items())), candidate_marks=marks)
    json.dump(report, sys.stdout, ensure_ascii=False, indent=1)


if __name__ == "__main__":
    main()
