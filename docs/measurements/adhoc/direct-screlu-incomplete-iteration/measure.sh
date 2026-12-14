#!/usr/bin/bash
set -euo pipefail
src=$(dirname "$0")
d=$1
tuning=$2
ref=$3
net=$PWD/data/direct-screlu-evaluation/d7a1edb63e8acab062eb24cc52fb137a610ffc8a94243c7a75f42c89e13f5451.bin
after=target/match-cache/9275575114332847564f57fbd2fe643dfe6b61b5/minase
before=target/match-cache/c4dda0b3881d2a7209dc012a8327ee20cb7dd662/minase
echo "$(basename "$net" .bin)  $net" | sha256sum -c
/usr/bin/bash "$src/build.sh" "$d" "$src/../direct-screlu-search-profile"
/usr/bin/bash "$src/baseline.sh" "$d"
for name in c1 c2; do
    case "$name" in
        c1) run=direct-screlu-search-coefficients-stc; n=151 ;;
        c2) run=direct-screlu-search-coefficients-ltc; n=139 ;;
    esac
    python3 -I "$src/interruptions.py" "$run" "$n" >"$d/$name.json"
    python3 -I "$src/cold.py" "$src" "$d" "$net" "$name" "$after" "$before"
done
out=$d/search
run=(python3 -I "$src/observe.py")
"${run[@]}" "$d/candidate" "$net" "$out" pilot "depth 30 nodes 4000000" 4d3c
"${run[@]}" "$d/candidate" "$net" "$out" traced "depth 30 nodes 128000000" 4d3c
cmp "$out"/{pilot,traced}.json
"${run[@]}" "$d/candidate" "$net" "$out" longer "depth 30 nodes 2048000000" 4d3c
"${run[@]}" "$after" "$net" "$out" original "depth 30 nodes 2048000000" 4d3c
cmp "$out"/{longer,original}.json
python3 -I "$src/windows.py" "$src" "$d" "$tuning/release/minase" "$net" "$ref/counter/values.jsonl"
python3 -I "$src/summary.py" "$d" | tee "$d/results.json"
