#!/bin/bash
# usage: probe-run.sh <tag> <budget> <ids...> ; env vars pass through
tag=$1; budget=$2; shift 2
X=/tmp/minase-mate-probe/target/release/examples/mate_probe; C=$HOME/board-games/minase/data/go-mate-vs-fmcs/positions.csv
i=8; for id in "$@"; do (taskset -c $i $X $C $budget 256 255 $id | sed "s/^/$tag /") > /tmp/probe-$tag-$id.txt 2>&1 & i=$((i+1)); [ $i -gt 19 ] && i=8; done; wait
cat /tmp/probe-$tag-*.txt | cut -c1-260
