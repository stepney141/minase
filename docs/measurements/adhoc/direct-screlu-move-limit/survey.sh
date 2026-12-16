#!/usr/bin/bash
set -euo pipefail
src=$(dirname "$(realpath "$0")")
len=$src/../direct-screlu-short-wins
mate=$src/../direct-screlu-checking-wins
replay=$src/../direct-screlu-resignation/replay.py
net=data/direct-screlu-evaluation/d7a1edb63e8acab062eb24cc52fb137a610ffc8a94243c7a75f42c89e13f5451.bin
old=target/match-cache/e057548780ba86738fd1c25bcd67ab24b49b7430/minase
a=target/match-cache/c4dda0b3881d2a7209dc012a8327ee20cb7dd662/minase
b=target/match-cache/9275575114332847564f57fbd2fe643dfe6b61b5/minase
short=$(realpath "$1")/target/release
solver=$(realpath "$2")/target/release/checking
d=$(realpath "$3")
run=$4
count=$5
spec=$run=$count
"$short/winners" "$run=2" >"$d/first-win.jsonl"
"$short/winners" "$spec" >"$d/winners.jsonl"
python3 -I "$len/winner_count.py" "$d/winners.jsonl" "$d/first-win.jsonl" "$spec" >"$d/winning.json"
for engine in "$a" "$b"; do
    python3 -I "$len/verify_wins.py" "$d/winning.json" "$engine" "$net"
done
jq -c '.overall, .missed_wins' "$d/winning.json"
"$solver" 65536 "$run=1-$count" >"$d/checking.jsonl"
python3 -I "$mate/verify.py" "$replay" "$old" "$net" "$d/checking.jsonl" 65536 >"$d/verified.jsonl"
wc -l "$d/verified.jsonl"
"$short/tail" 24 "$run=2" >"$d/first.jsonl"
"$short/tail" 4096 "$spec" >"$d/other.jsonl"
python3 -I "$len/count.py" "$d/other.jsonl" "$d/first.jsonl" "$spec" >"$d/outcomes.json"
jq -c '.overall, .ending' "$d/outcomes.json"
sha256sum "$d"/{winning.json,winners.jsonl,checking.jsonl,verified.jsonl,other.jsonl,outcomes.json}
