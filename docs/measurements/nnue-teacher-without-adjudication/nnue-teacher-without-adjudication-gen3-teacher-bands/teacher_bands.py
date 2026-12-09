#!/usr/bin/env python3
"""αβ探索の教師ファイル（MNSD版3）の局面を、除外の印と探索値の絶対値の帯で数える。

形式の定義は crates/minase/src/training/records.rs のモジュールのコメントにある。
各本の生成ログ（<ログのディレクトリ>/<本の名前>.log）の記録局面数と除外の件数とも照合し、
一致しなければ例外で止まる。

  teacher_bands.py --logs <ログのディレクトリ> <本> ... > bands.json
"""
import argparse
import json
import sys
from concurrent.futures import ProcessPoolExecutor
from pathlib import Path

import numpy as np

HEADER_LEN = 152
GAME_HEADER_LEN = 161
ITEM = np.dtype([("move", "<u2"), ("value", "<i2"), ("flags", "u1"), ("candidates", "<u2")])
# 除外理由（records.rsの項目の4バイト目の下位3ビット）。
REASONS = {0: "none", 1: "mate_band", 2: "tactical", 3: "repetition", 4: "check"}
NO_VALUE = 0x08
# 探索値の絶対値の帯の下端（cp）。最後の帯は上端を持たない。
# 0〜4,000の区切りは先読みなしの教師の集計（nnue-teacher-decided-positions）と同じで、
# 4,250は評価値による打ち切りの閾値である。
EDGES = (0, 200, 500, 1000, 2000, 4000, 4250)
# 対局ヘッダの終局理由（records.rsのモジュールのコメント）。
ENDINGS = {1: "royal_capture", 2: "repetition_win", 3: "bare_pieces_win", 4: "bare_king_win",
           5: "no_legal_moves", 6: "checkmate", 7: "resignation", 8: "repetition_draw",
           9: "bare_pieces_draw", 10: "bare_king_draw", 11: "agreement", 12: "mate_in_three",
           13: "evaluation_adjudication", 14: "max_ply_draw"}


def band_counts(values):
    index = np.searchsorted(EDGES, np.abs(values.astype(np.int32)), side="right") - 1
    return np.bincount(index, minlength=len(EDGES)).tolist()


def read_book(path):
    data = Path(path).read_bytes()
    if data[:4] != b"MNSD" or int.from_bytes(data[4:8], "little") != 3:
        raise RuntimeError(f"{path}: not MNSD version 3")
    if data[112] != 0:
        raise RuntimeError(f"{path}: not an alpha-beta teacher")
    seed = int.from_bytes(data[128:136], "little")
    games = int.from_bytes(data[136:144], "little")
    total_items = int.from_bytes(data[144:152], "little")
    offset = HEADER_LEN
    blocks = []
    endings = {}
    plies = 0
    for _ in range(games):
        header = data[offset:offset + GAME_HEADER_LEN]
        reason = header[6]
        opening = int.from_bytes(header[8:10], "little")
        n = int.from_bytes(header[10:14], "little")
        offset += GAME_HEADER_LEN
        items = np.frombuffer(data, dtype=ITEM, count=n, offset=offset)
        offset += n * ITEM.itemsize
        blocks.append(items)
        endings[ENDINGS[reason]] = endings.get(ENDINGS[reason], 0) + 1
        plies += opening + n - 1
    if offset != len(data):
        raise RuntimeError(f"{path}: {len(data) - offset} trailing bytes")
    items = np.concatenate(blocks)
    if len(items) != total_items:
        raise RuntimeError(f"{path}: item count {len(items)} != header {total_items}")
    if items["candidates"].any():
        raise RuntimeError(f"{path}: policy candidates are not expected in an alpha-beta teacher")
    valued = items[(items["flags"] & NO_VALUE) == 0]
    reasons = valued["flags"] & 0x07
    if (reasons > 4).any():
        raise RuntimeError(f"{path}: undefined exclusion reason")
    return dict(
        book=Path(path).name, seed=seed, games=games, items=int(total_items), plies=plies, endings=endings,
        valued=len(valued),
        marks={name: int((reasons == code).sum()) for code, name in REASONS.items()},
        recorded_bands=band_counts(valued["value"][reasons == 0]),
        check_bands=band_counts(valued["value"][reasons == 4]),
    )


def log_summary(path):
    summary = {}
    for line in Path(path).read_text().splitlines():
        key, sep, value = line.partition(": ")
        if sep and key in ("recorded_positions", "excluded_mate_band_in_saved_games",
                           "excluded_tactical_in_saved_games", "excluded_repetition_in_saved_games"):
            summary[key] = int(value)
    return summary


def check_against_log(book, log):
    expected = dict(none=log["recorded_positions"], mate_band=log["excluded_mate_band_in_saved_games"],
                    tactical=log["excluded_tactical_in_saved_games"],
                    repetition=log["excluded_repetition_in_saved_games"])
    for key, value in expected.items():
        if book["marks"][key] != value:
            raise RuntimeError(f"{book['book']}: {key} {book['marks'][key]} != log {value}")


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--logs", required=True, type=Path)
    parser.add_argument("--workers", type=int, required=True)
    parser.add_argument("books", nargs="+")
    args = parser.parse_args()
    with ProcessPoolExecutor(args.workers) as pool:
        books = list(pool.map(read_book, args.books))
    for book in books:
        check_against_log(book, log_summary(args.logs / (Path(book["book"]).stem + ".log")))
    total = dict(books=len(books), games=sum(b["games"] for b in books), plies=sum(b["plies"] for b in books),
                 valued=sum(b["valued"] for b in books))
    total["mean_plies"] = total["plies"] / total["games"]
    total["endings"] = {}
    for b in books:
        for k, v in b["endings"].items():
            total["endings"][k] = total["endings"].get(k, 0) + v
    total["marks"] = {name: sum(b["marks"][name] for b in books) for name in REASONS.values()}
    for key in ("recorded_bands", "check_bands"):
        counts = [sum(b[key][i] for b in books) for i in range(len(EDGES))]
        total[key] = [dict(lower=EDGES[i], upper=EDGES[i + 1] if i + 1 < len(EDGES) else None, count=c,
                           fraction=c / sum(counts) if sum(counts) else None) for i, c in enumerate(counts)]
    json.dump(dict(total=total, books=books), sys.stdout, ensure_ascii=False, indent=1)


if __name__ == "__main__":
    main()
