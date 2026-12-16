#!/usr/bin/bash
# 使い方: measure.sh <タグ> <エンジン> <コア（カンマ区切り）> <条件>...
# 訪問数固定の条件と時間制限つきの条件を、タグつきのCSVとJSONへ書き出す。
set -euo pipefail
TAG=$1
ENGINE=$2
CORES=$3
shift 3
REPO=/home/stepney141/board-games/minase
S=/tmp/mss/scripts/measure_final.py
EV=/mnt/synology_nas/minase/nnue/nets/415020879b9086772acb168397dfa406a1432350c151f87b635b3f271153d1a9.bin
O=/tmp/mss/out
ALIGN=$REPO/data/go-mate-vs-fmcs-aligned-conditions
CORPUS=$REPO/docs/measurements/mate-search/mate-search-corpus-v1/corpus.json
FIRST=${CORES%%,*}
cd "$REPO"
for cond in "$@"; do
  echo "=== $TAG $cond $(date +%H:%M:%S)"
  common=(run --cond "cond-$cond" --engine "$ENGINE" --referee-engine /tmp/mss/bin/minase-base --eval-file "$EV"
    --out-csv "$O/$TAG-cond-$cond.csv" --out-json "$O/$TAG-cond-$cond.json")
  case $cond in
    s | ms | v) python3 "$S" "${common[@]}" --cores "$FIRST" --matenro-json /tmp/mss/data/matenro.json ;;
    n | ns) python3 "$S" "${common[@]}" --cores "$CORES" --long-problems /tmp/mss/data/long_problems.csv ;;
    a) python3 "$S" "${common[@]}" --cores "$CORES" --positions "$ALIGN/positions.csv" ;;
    c) python3 "$S" "${common[@]}" --cores "$FIRST" --corpus "$CORPUS" ;;
    c2) python3 "$S" "${common[@]}" --cores "$CORES" --corpus "$CORPUS" ;;
    b | d | l | m | t) python3 "$S" "${common[@]}" --cores "$CORES" --problems "$ALIGN/problems.csv" ;;
    *) echo "unknown condition $cond" >&2; exit 2 ;;
  esac
done
echo "=== $TAG finished $(date +%H:%M:%S)"
