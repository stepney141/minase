#!/usr/bin/bash
set -euo pipefail
src=$(dirname "$(realpath "$0")")
solver=$(realpath "$1")/target/release/checking
module=$src/../direct-screlu-resignation/replay.py
mate=$src/../direct-screlu-checking-wins
old=target/match-cache/e057548780ba86738fd1c25bcd67ab24b49b7430/minase
net=data/direct-screlu-evaluation/d7a1edb63e8acab062eb24cc52fb137a610ffc8a94243c7a75f42c89e13f5451.bin
for folder in "$2" "$3"; do
    shallow=$folder/checking.jsonl
    deep=$folder/deep.jsonl
    test ! -e "$deep"
    jq -r 'select(.unknown != {}) | "\(.run)=\(.pair)-\(.pair)"' "$shallow" | sort -u >"$folder/uncertain.txt"
    mapfile -t specs <"$folder/uncertain.txt"
    (( ${#specs[@]} > 0 ))
    "$solver" 1048576 "${specs[@]}" >"$deep"
    python3 -I "$mate/verify.py" "$module" "$old" "$net" "$deep" 1048576 >"$folder/confirmed.jsonl"
    python3 -I "$src/compare.py" "$shallow" "$deep" | tee "$folder/recounts.json"
done
