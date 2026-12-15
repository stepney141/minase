#!/usr/bin/bash
# 無負荷の枠で、時間を測る条件Sと条件MSを性能コア0で順に実行する。
set -euo pipefail
M=/tmp/mss/scripts/measure.sh
B=/tmp/mss/bin
echo "=== noload start $(date +%H:%M:%S) load=$(cut -d' ' -f1-3 /proc/loadavg)"
"$M" base "$B/minase-base" 0 s
"$M" p3 "$B/minase-p3" 0 s
"$M" p4 "$B/minase-p4" 0 s
MSS_LB_DIV=4 MSS_REPEAT=expand "$M" p6expand "$B/minase-p6" 0 s
MSS_LB_DIV=4 MSS_REPEAT=expand "$M" p6expand "$B/minase-p6" 0 ms
MSS_LB_DIV=4 MSS_REPEAT=expand "$M" p12expand "$B/minase-p12" 0 ms
MSS_LB_DIV=4 MSS_REPEAT=close "$M" p12close "$B/minase-p12" 0 ms
"$M" base "$B/minase-base" 0 ms
MSS_LB_DIV=4 "$M" p1 "$B/minase-p1" 0 ms
echo "=== noload end $(date +%H:%M:%S) load=$(cut -d' ' -f1-3 /proc/loadavg)"
