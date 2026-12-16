#!/usr/bin/bash
set -euo pipefail
src=$(dirname "$0")
d=$1
bin=target/match-cache/9275575114332847564f57fbd2fe643dfe6b61b5/minase
net=$PWD/data/direct-screlu-evaluation/d7a1edb63e8acab062eb24cc52fb137a610ffc8a94243c7a75f42c89e13f5451.bin
run=direct-screlu-search-coefficients-stc
case "$2" in
  fresh)
    for multiple in 4 1; do
        case "$multiple" in
            4) tag=all ;;
            1) tag=control ;;
        esac
        python3 -I "$src/replay.py" "$bin" "$net" "$run" 151 candidate 0 329 "$multiple" >"$d/$tag.jsonl"
    done
    ;;
  saved)
    for tag in all control; do
        gzip -cd "$src/$tag.jsonl.gz" >"$d/$tag.jsonl"
    done
    ;;
  *) exit 1 ;;
esac
for cap in 400000 2000000; do
    case "$cap" in
        400000) tag=low ;;
        2000000) tag=high ;;
    esac
    python3 -I "$src/evaluate.py" "$src" "$bin" "$net" "$run" "$d/all.jsonl" "$d/control.jsonl" 0 329 "$cap" >"$d/$tag.jsonl"
done
python3 -I "$src/summary.py" "$d" | tee "$d/result.json"
python3 -I "$src/trace.py" "$src" "$d" "$run" search 0 329 >"$d/reviewed.jsonl"
python3 -I "$src/trace.py" "$src" "$d" "$run" play 0 329 >"$d/continuations.jsonl"
python3 -I "$src/outcomes.py" "$src" "$d" "$run" |tee "$d/compared.json"
