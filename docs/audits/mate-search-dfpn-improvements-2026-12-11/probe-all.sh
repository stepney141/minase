#!/bin/bash
# usage: probe-all.sh <出力名> <訪問数上限> [問題ID...]
# 環境変数（MATE_*）はそのまま mate_probe へ渡る。1問を1コアに固定し、20問を並列に解く。
# 置換表は256 MiB、最大手数は255。出力は /tmp/mate-probe/<出力名>.txt。リポジトリのルートで実行する。
set -eu
tag=$1; budget=$2; shift 2
here=$(cd "$(dirname "$0")" && pwd)
probe=/tmp/minase-mate-probe/target/release/examples/mate_probe
positions=$PWD/data/go-mate-vs-fmcs/positions.csv
out=/tmp/mate-probe
rm -rf "$out/$tag"; mkdir -p "$out/$tag"
if [ $# -gt 0 ]; then ids=$(printf '%s\n' "$@"); else ids=$(cut -d, -f1 "$positions" | tail -n +2); fi
echo "$ids" | /usr/bin/xargs -P 20 -n 1 --process-slot-var=SLOT sh -c \
  'taskset -c $SLOT '"$probe"' '"$positions"' '"$budget"' 256 255 $0 > '"$out/$tag"'/$0.txt 2>&1'
cat "$out/$tag"/*.txt > "$out/$tag.txt"
python3 "$here/summary.py" "$out/$tag.txt"
