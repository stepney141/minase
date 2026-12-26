#!/bin/bash
# 使い方: FMCS_EXE=<fmcs.exeの絶対パス> WINEPREFIX=<wineの環境> run.sh <名前> [fmcsのオプション...]
# <名前>.fmi（UTF-8）を解かせ、出力ファイルを <名前>.out.txt、画面出力を <名前>.screen.txt（どちらもUTF-8）に書く。
set -u
: "$FMCS_EXE" "$WINEPREFIX"
n=$1; shift
d=$(mktemp -d); iconv -f UTF-8 -t CP932 "$n.fmi" | sed 's/$/\r/' > "$d/p.fmi"
( cd "$d" && WINEDEBUG=-all timeout 300 script -f -q -e -c "wine $FMCS_EXE /Ip.fmi /Oout.fmo /XV $*" screen.log < /dev/null > /dev/null 2>&1; echo "exit=$?" )
if [ -f "$d/out.fmo" ]; then iconv -f CP932 -t UTF-8 "$d/out.fmo" | tr -d '\r' > "$n.out.txt"; else echo "no output" > "$n.out.txt"; fi
python3 - "$d/screen.log" > "$n.screen.txt" <<'PY'
import sys,re
raw=open(sys.argv[1],'rb').read().decode('utf-8','replace')
raw=re.sub(r'\x1b\[[0-9;?]*[A-Za-z]|\x1b\][^\x07]*\x07','',raw)
out=[]
for line in raw.splitlines():
    try: out.append(line.encode('cp437').decode('cp932'))
    except Exception: out.append(line)
print('\n'.join(out))
PY
rm -rf "$d"
