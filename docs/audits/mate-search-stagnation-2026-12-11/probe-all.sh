#!/bin/bash
# usage: probe-all.sh <tag> <budget> ; env passes through. 12 E-cores.
tag=$1; budget=$2
X=/tmp/minase-mate-probe/target/release/examples/mate_probe; C=$HOME/board-games/minase/data/go-mate-vs-fmcs/positions.csv
mkdir -p /tmp/probe-all/$tag
cut -d, -f1 $C | tail -n +2 | /usr/bin/xargs -P 20 -n 1 --process-slot-var=SLOT sh -c 'taskset -c $SLOT '$X' '$C' '$budget' 256 255 $0 > /tmp/probe-all/'$tag'/$0.txt 2>&1'
cat /tmp/probe-all/$tag/*.txt > /tmp/probe-all/$tag.txt
python3 - "$tag" <<'P'
import re,sys,statistics as st
tag=sys.argv[1]; rows=[]
for l in open(f'/tmp/probe-all/{tag}.txt'):
    d=dict(kv.split('=',1) for kv in l.split()[1:]); d['id']=l.split()[0]; rows.append(d)
n=len(rows); v=lambda k:[int(r[k]) for r in rows]
c={s:sum(r['verified']==s for r in rows) for s in ('Mate','NoMate','Unknown')}
core={s:sum(r['core']==s for r in rows) for s in ('mate','nomate','unknown')}
print(tag,'n',n,'verified',c,'core',core,'visits',sum(v('visits')),'nodes',sum(v('nodes')),'unique',sum(v('unique')),'verifier',sum(v('verifier')),'secs',round(sum(float(r['secs']) for r in rows)))
P
