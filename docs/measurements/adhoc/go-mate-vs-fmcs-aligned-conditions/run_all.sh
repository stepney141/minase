#!/bin/bash
# fmcsの3条件とminaseの2条件を、fmcsとminaseを交互に並べて順に実行する。
# 環境変数: B（測定ディレクトリ）、W（fmcs.exe、wineprefix、および問題ファイルのあるディレクトリ）、
# ENGINE（minaseのバイナリ）、EVAL（isready が要求する評価ネットのファイル）。
# どちらのソルバも、性能コア0〜7に1問ずつ固定して8問を並列に解く。wineserver、minaseを起動するスクリプト、
# および負荷の監視は効率コア8〜19に置く。
# 条件の前後に、稼働中のコンテナごとの累積CPU時間、負荷平均、およびコアごとの累積CPU時間を run.log に記録し、
# 測定中は10秒ごとに、ソルバとwineserver以外でCPUを20%以上使ったプロセスを other-load.log に記録する
# （行の時刻は、10秒間の採取を始めた時刻である）。
set -u
D=$(cd "$(dirname "$0")" && pwd)
export B W

snapshot() {
  echo "$(date +'%F %T') $1 loadavg $(cut -d' ' -f1-3 /proc/loadavg)"
  for c in $(docker ps -q --no-trunc); do
    echo "  container $(docker inspect -f '{{.Name}}' "$c") usage_usec $(awk '$1 == "usage_usec" {print $2}' "/sys/fs/cgroup/system.slice/docker-$c.scope/cpu.stat")"
  done
  echo "  busy:idle $(awk '/^cpu[0-9]+ / {printf "%s=%d:%d ", $1, $2 + $3 + $4 + $7 + $8, $5 + $6}' /proc/stat)"
}

watch_other_load() {
  while :; do
    top -b -n 2 -d 10 -w 160 -o %CPU | awk -v t="$(date +'%F %T')" \
      '/^top -/ {n++} n == 2 && $1 ~ /^[0-9]+$/ && $9 + 0 >= 20 && $12 !~ /^(fmcs\.exe|minase|wineserver)/ {print t, $1, $9, $12}'
  done
}

fmcs() {
  export COND=$1 OPTS="$2" PLY="$3"
  snapshot "fmcs-$COND start"
  tail -n +2 "$B/problems.csv" | cut -d, -f1 | /usr/bin/xargs -P 8 -n 1 --process-slot-var=SLOT "$D/run_fmcs.sh"
  snapshot "fmcs-$COND end"
}

minase() {
  snapshot "minase-$1 start"
  taskset -c 8-19 python3 "$D/run_minase.py" --engine "$ENGINE" --eval-file "$EVAL" --problems "$B/problems.csv" \
    --rules JCSA --hash-mib 1024 --time-ms 300000 --goal "$2" --cores 0,1,2,3,4,5,6,7 \
    --out "$B/minase-$1.csv" > "$B/minase-$1.log" 2>&1 || echo "minase-$1 failed"
  snapshot "minase-$1 end"
}

taskset -c 8-19 bash -c "$(declare -f watch_other_load); watch_other_load" >> "$B/other-load.log" &
watcher=$!
WINEPREFIX=$W/wineprefix WINEDEBUG=-all taskset -c 8-19 wineserver -p
{
  fmcs any "/ENSSM /ENSAM" 255   # 詰みを1つ示す。手数の上限は255手。
  minase any any
  fmcs full "/L2" 255            # 早詰の確認と余詰の検索まで行う。手数の上限は255手。
  minase full shortest_and_cooks
  fmcs full-n "/L2" ""           # 同上。手数の上限は作品集に記された手数（#n）。
} >> "$B/run.log" 2>&1
WINEPREFIX=$W/wineprefix wineserver -k
pkill -P "$watcher"; kill "$watcher"
