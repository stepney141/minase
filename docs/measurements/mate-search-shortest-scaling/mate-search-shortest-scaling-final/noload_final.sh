#!/usr/bin/bash
# 無負荷の枠で、時間を測る条件を順に実行する。
# 条件Sと条件MSは性能コア0に固定した1プロセス、条件B、条件D、および条件Tは性能コア0から4の5並列で実行する。
# 基準ビルドは置換表1,024 MiBの条件で1プロセスが約2.3 GiBを使い、審判のプロセスも加わるため、7並列では共有のメモリ上限を超える。
set -euo pipefail
M=/tmp/mss/scripts/measure.sh
B=/tmp/mss/bin
P=0,1,2,3,4
echo "=== noload start $(date +%H:%M:%S) load=$(cut -d' ' -f1-3 /proc/loadavg)"
# 条件Sと条件MSは11:20から11:51に実行済みである。
for cond in b d t; do
  "$M" base "$B/minase-base" "$P" "$cond"
  "$M" final "$B/minase-final" "$P" "$cond"
done
echo "=== noload end $(date +%H:%M:%S) load=$(cut -d' ' -f1-3 /proc/loadavg)"
