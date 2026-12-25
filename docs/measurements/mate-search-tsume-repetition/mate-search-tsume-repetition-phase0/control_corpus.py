#!/usr/bin/env python3
"""固定局面集の各局面から、対照の入力を作る。

python3 control_corpus.py --input corpus.json --referee-engine minase-base --out corpus-control.json

対照の入力は、元の規則セットで入力の着手列を適用した後の問題図を、USIの独自コマンド d が返す
拡張SFENで取り出し、着手列を空にして、反復規則をR1に置き換えたものである。
問題図より前の履歴と、反復規則R2およびR3による着手の禁止を入力から取り除くので、
反復を対局の規則で裁定する版でも、問題図からの履歴だけで結果が決まる。
"""

from __future__ import annotations

import argparse
from pathlib import Path

from measure import Position, diagram, read_json, sha256, usi, write_json


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    for arg in ("input", "referee-engine", "out"):
        parser.add_argument(f"--{arg}", required=True, type=Path)
    args = parser.parse_args()
    rows = read_json(args.input)["positions"]
    positions = []
    with usi(args.referee_engine, 0, args.out.parent) as (ref, _):
        for row in rows:
            item = Position(row["id"], row["rules"], row.get("base_sfen", row["sfen"]),
                            tuple(row.get("moves", ())))
            control = diagram(ref, item)
            positions.append(dict(id=row["id"], rules=control.rules, sfen=control.sfen, moves=[],
                                  original_rules=row["rules"], original_moves=len(item.moves)))
    write_json(args.out, dict(meta=dict(source_sha256=sha256(args.input),
                                        referee_engine_sha256=sha256(args.referee_engine)),
                              positions=positions))
    print(f"{args.out}: {len(positions)} positions")


if __name__ == "__main__":
    main()
