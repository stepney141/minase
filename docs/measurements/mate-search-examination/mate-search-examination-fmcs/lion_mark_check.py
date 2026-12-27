#!/usr/bin/env python3
"""fmcsの木に合流する手順があるのに非限定が出ない行について、鍵の食い違いをデバッガで観察する。

enssm_check.py が作った実行ディレクトリ（work/fmcs_runs/enssm/<id>_<分岐までの手数>_normal。fmcsの本手順を
分岐の直前まで手順指定したもの）を fmcs_gdb.py で実行し、余詰の検索の後の注記の分類（FUN_140011d00）の
入口で読んだ手順の表から、分岐の手で本手順と分かれる手順のそれぞれについて次を表示する。

- 詰上がりの鍵（手順を再生して作ったもの）が本手順と同じか。違う場合は、差が「獅子を取った印」の値か。
- 詰上がりの鍵が同じ場合、最後に着手が違う手数より後の節点の鍵（探索中に作ったもの）が本手順と同じか。
  違う場合は、差が「獅子を取った印」の値か。

引数は <id> <分岐までの手数> の組を並べる。
"""
import json
import subprocess
import sys
from pathlib import Path


def xor(a, b):
    return "%016x" % (int(a, 16) ^ int(b, 16))


def main():
    for pid, ply in zip(sys.argv[1::2], map(int, sys.argv[2::2])):
        out = Path(f"work/dbg/{pid}_{ply}")
        subprocess.run([sys.executable, "fmcs_gdb.py", "--run-dir", f"work/fmcs_runs/enssm/{pid}_{ply}_normal",
                        "--out", str(out)], check=True, stdout=subprocess.DEVNULL)
        events = [json.loads(l) for l in (out / "trace.jsonl").read_text().splitlines()]
        last = [e for e in events if e["at"] == "classify" and e["after_cook_search"] == 1][-1]
        marks = dict(zip(last["lion_marks"], ("獅子を移動先で取った印", "獅子を経由升で取った印")))
        zero = "0" * 16
        name = lambda d: "同じ" if d == zero else marks.get(d, "ほかの値 " + d)
        main_line = next(l for l in last["lines"] if l["flags"] & 0x1000)
        registered = [(e["line"], hex(e["kind"]), e["ply"], e["until"]) for e in events[events.index(last):]
                      if e["at"] == "register"]
        print(f"== {pid} 分岐 {ply + 1}手目  手順 {len(last['lines'])}本  分類の後に登録された注記 {registered}")
        for line in last["lines"]:
            diff = [k for k in range(len(line["moves"])) if line["moves"][k] != main_line["moves"][k]]
            if line is main_line or not diff or diff[0] != ply:
                continue
            d1, d2 = xor(line["key1"], main_line["key1"]), xor(line["key2"], main_line["key2"])
            text = f"  手順{line['index']}: 着手の違う手数 {[k + 1 for k in diff]} 詰上がりの鍵 攻め方={name(d1)} 受け方={name(d2)}"
            if d1 == zero and d2 == zero:
                after = set()
                for k in range(diff[-1], len(line["moves"])):
                    a, b = line["node_keys"][k].split(), main_line["node_keys"][k].split()
                    after.add((name(xor(a[0], b[0])), name(xor(a[1], b[1]))))
                text += f" 最後の違いより後の節点の鍵（攻め方, 受け方）={sorted(after)}"
            print(text)


if __name__ == "__main__":
    main()
