#!/usr/bin/env python3
"""fmcs.exe を wine のデバッガ（winedbg --gdb）の下で動かし、手順の集計と注記の登録を観察する。

  python3 fmcs_gdb.py --run-dir work/fmcs_runs/exp/kh39_18 --out work/dbg/kh39_18 [--options "/L1000 /ENSSM"]

--run-dir の p.fmi（手順指定を含む問題ファイル）を --out に写して、fmcs.exe を winedbg の gdb 接続で起動し、
gdb（Python つき）から次の2か所にブレークポイントを置く。イメージの基底は 0x140000000 である。

  0x140011d00  注記の分類 FUN_140011d00 の入口。引数（ecx: 余詰の検索の後なら1）と、集めた手順の表を読む。
               表は *(0x140047cc0) から 0x2c バイトずつ、本数は *(int*)0x140046d50 + 1。
               各要素: +0x00 節点の配列へのポインタ（k手目の節点は [k]）、+0x08 詰上がりの局面へのポインタ、
               +0x10 印（0x1000: 解として出力済み、0x4000/0x8000: 組の中の代表かどうか）、+0x12 付いた注記の種類、+0x14 組の番号。
               詰上がりの局面: +0x08 と +0x10 が2本の鍵、+0xb0 が手数。
               0x1400bb1c8 と 0x1400bb1c0 は、獅子または成獅子を取った印として鍵に足す値（移動先で取った場合と経由升で取った場合）。
               節点: +0x20 と +0x28 が探索中に作った局面の2本の鍵、+0x36 から8バイトが着手（駒、移動元、移動先、経由升、取った駒、経由升で取った駒、成否の印、予備）。
  0x140016780  注記の登録 FUN_140016780 の入口。引数は ecx: 手順の番号、dx: 種類
               （0x100 最終手余詰、0x200 最終手前変化、0x400 変化、0x800 余詰、0x1000 非限定、0x8000 獲順）、
               r8w: 手数、r9w: 非限定の「…手目まで」。

読み出した値を --out の trace.jsonl に1行1件で書く。fmcs の出力は --out の out.fmo に残る。
"""
import argparse
import os
import re
import shutil
import subprocess
import time
from pathlib import Path

GDB_SCRIPT = r'''
import gdb, json
OUT = open("trace.jsonl", "w")
inf = None

def u(addr, size):
    return int.from_bytes(bytes(gdb.selected_inferior().read_memory(addr, size)), "little")

def reg(name):
    return int(gdb.parse_and_eval("$" + name)) & 0xffffffffffffffff

class Classify(gdb.Breakpoint):
    def stop(self):
        table = u(0x140047cc0, 8)
        count = u(0x140046d50, 4)
        count = count - (1 << 32) if count >> 31 else count
        n = u(0x140048004, 2)
        lines = []
        for i in range(count + 1):
            e = table + i * 0x2c
            nodes, final = u(e, 8), u(e + 8, 8)
            moves, node_keys = [], []
            for k in range(1, n + 1):
                node = u(nodes + 8 * k, 8)
                if node == 0:
                    break
                moves.append("%016x" % u(node + 0x36, 8))
                node_keys.append("%016x %016x" % (u(node + 0x20, 8), u(node + 0x28, 8)))
            lines.append({"index": i, "flags": u(e + 0x10, 2), "kinds": u(e + 0x12, 2), "group": u(e + 0x14, 2),
                          "key1": "%016x" % u(final + 8, 8), "key2": "%016x" % u(final + 0x10, 8),
                          "length": u(final + 0xb0, 2), "moves": moves, "node_keys": node_keys})
        OUT.write(json.dumps({"at": "classify", "after_cook_search": reg("rcx") & 0xffffffff, "plies": n,
                              "lion_marks": ["%016x" % u(0x1400bb1c8, 8), "%016x" % u(0x1400bb1c0, 8)],
                              "lines": lines}) + "\n")
        OUT.flush()
        return False

class Register(gdb.Breakpoint):
    def stop(self):
        OUT.write(json.dumps({"at": "register", "line": reg("rcx") & 0xffffffff, "kind": reg("rdx") & 0xffff,
                              "ply": reg("r8") & 0xffff, "until": reg("r9") & 0xffff}) + "\n")
        OUT.flush()
        return False

gdb.execute("set pagination off")
gdb.execute("set confirm off")
gdb.execute("target remote localhost:%s" % PORT)
# winedbg の下ではコンソールの操作（行の消去、カーソル移動）が失敗して fmcs が終了コード6で止まるので、
# 画面表示の補助関数7個の先頭を、実行中のメモリの上だけで ret（0xc3）に書き換える。ファイルは書き換えない。
for addr in (0x14001a2d0, 0x14001a480, 0x14001a610, 0x14001a690, 0x14001a740, 0x14001a940, 0x14001a9e0):
    gdb.execute("set {unsigned char}%d = 0xc3" % addr)
# 同じ理由で画面への出力が書込みエラーになり、終了コード2で止まるので、手順の出力の後の ferror の検査
# （0x140013a36 の je）を、無条件の jmp（0xeb）に書き換える。
gdb.execute("set {unsigned char}0x140013a36 = 0xeb")
Classify("*0x140011d00")
Register("*0x140016780")
gdb.execute("continue")
'''


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--run-dir", type=Path, required=True, help="p.fmi のあるディレクトリ")
    ap.add_argument("--out", type=Path, required=True)
    ap.add_argument("--options", default="/L1000")
    ap.add_argument("--exe", type=Path,
                    default=Path("/home/stepney141/board-games/minase/data/fmcs-tsume-collection/bin/fmcs.exe"))
    ap.add_argument("--wineprefix", type=Path, default=Path("work/wineprefix"))
    ap.add_argument("--launcher", default="compute taskset -c 8-19")
    ap.add_argument("--timeout", type=int, default=600)
    args = ap.parse_args()
    if args.out.exists():
        shutil.rmtree(args.out)
    args.out.mkdir(parents=True)
    shutil.copy(args.run_dir / "p.fmi", args.out / "p.fmi")
    env = dict(os.environ, WINEPREFIX=str(args.wineprefix.resolve()))
    # fmcs はコンソール（80桁以上）を要るので、疑似端末（script）の中で起動する。
    inner = " ".join(["winedbg", "--gdb", "--no-start", str(args.exe.resolve()), "/Ip.fmi", "/Oout.fmo",
                      *args.options.split(), "/LT=5M"])
    cmd = [*args.launcher.split(), "script", "-f", "-q", "-e", "-c", inner, "winedbg.log"]
    proxy = subprocess.Popen(cmd, cwd=args.out, env=env, stdin=subprocess.DEVNULL, stdout=subprocess.DEVNULL,
                             stderr=subprocess.DEVNULL, start_new_session=True)
    port = None
    for _ in range(100):
        log = args.out / "winedbg.log"
        m = re.search(r"target remote localhost:(\d+)", log.read_text(errors="replace")) if log.exists() else None
        if m:
            port = m.group(1)
            break
        time.sleep(0.2)
    if port is None:
        proxy.kill()
        raise SystemExit("winedbg が gdb の接続先を出力しなかった")
    (args.out / "gdb.py").write_text(f"PORT = {port}\n" + GDB_SCRIPT)
    try:
        subprocess.run(["gdb", "-q", "-batch", "-x", "gdb.py"], cwd=args.out, stdout=open(args.out / "gdb.log", "w"),
                       stderr=subprocess.STDOUT, timeout=args.timeout)
    finally:
        try:
            os.killpg(proxy.pid, 9)
        except ProcessLookupError:
            pass
    print((args.out / "trace.jsonl").resolve())


if __name__ == "__main__":
    main()
