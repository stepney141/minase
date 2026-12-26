#!/usr/bin/env python3
"""検討の注記に添えられた手順を別プロセスで再生し、合流の手数を確かめる。

python3 -B check_merges.py --referee-engine <実行ファイル> --problems <problems.csv> <条件のJSON>...

変化、最終手前変化、非限定、および余詰の注記について、本手順の先頭 p 手、分岐の手、添えられた手順の順に
再生した局面を、本手順の同じ手数の局面と比べる。局面は審判の `d` の出力（盤、先獅子、成り権の保留、鍵）で比べる。

- 合流の手数 j を持つ注記: j 手目で初めて本手順と同じ局面になり、以後の着手が本手順と一致すること。
- 合流しない注記: 添えられた手順が、終局より前に本手順と同じ局面を通らないこと。

終局の局面は `d` で表示できないので比べない。添えられた1本の手順だけを確かめる検査であり、
合流する別の経路がないことは確かめない。
"""

from __future__ import annotations

import argparse
import csv
import json
import subprocess
from collections import Counter
from pathlib import Path

KINDS = ("variation", "final_reply_variation", "non_limiting", "cook")


class Referee:
    def __init__(self, engine):
        self.proc = subprocess.Popen([engine, "--protocol", "usi"], stdin=subprocess.PIPE,
                                     stdout=subprocess.PIPE, text=True)
        self.send("usi")
        while "usiok" not in self.proc.stdout.readline():
            pass
        self.send("setoption name RuleSet value JCSA")
        self.cache = {}

    def send(self, command):
        self.proc.stdin.write(command + "\n")
        self.proc.stdin.flush()

    def position(self, sfen, moves):
        key = (sfen, tuple(moves))
        if key not in self.cache:
            self.send(f"position sfen {sfen}" + (" moves " + " ".join(moves) if moves else ""))
            self.send("d")
            self.send("end-of-display")
            out = []
            while "end-of-display" not in (line := self.proc.stdout.readline().strip()):
                out.append(line)
            if any(line.startswith("info string error") for line in out):
                raise ValueError(f"cannot display the position after {len(moves)} moves: {out[0]}")
            self.cache[key] = tuple(line for line in out if not line.startswith(("move ", "status")))
        return self.cache[key]


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--referee-engine", required=True, type=Path)
    parser.add_argument("--problems", required=True, type=Path)
    parser.add_argument("inputs", nargs="+", type=Path)
    args = parser.parse_args()
    with args.problems.open(encoding="utf-8", newline="") as f:
        sfens = {row["id"]: row["sfen"] for row in csv.DictReader(f)}
    ref = Referee(args.referee_engine)
    counts, failures = Counter(), []
    for path in args.inputs:
        for r in json.loads(path.read_text(encoding="utf-8"))["records"]:
            main_line, sfen = r["moves"], sfens[r["id"]]
            for note in r["notes"]:
                if note["kind"] not in KINDS:
                    continue
                ply, branch = note["ply"], [note["move"], *note["line"]]

                def same(k):
                    return ref.position(sfen, main_line[:k]) == ref.position(sfen, main_line[:ply] + branch[:k - ply])

                complete = ply + len(branch) == len(main_line)
                if isinstance(note["merge"], int):
                    j = note["merge"]
                    ok = (complete and (j == len(main_line) or same(j)) and main_line[j:] == branch[j - ply:]
                          and not any(same(k) for k in range(ply + 1, j)))
                    label = "merging"
                else:
                    ok = complete and not any(same(k) for k in range(ply + 1, len(main_line)))
                    label = "not merging"
                counts[(path.name, note["kind"], label, "ok" if ok else "FAILED")] += 1
                if not ok:
                    failures.append((path.name, r["id"], ply, note["kind"]))
    for key, count in sorted(counts.items()):
        print(*key, count)
    print("failures:", failures)
    return bool(failures)


if __name__ == "__main__":
    raise SystemExit(main())
