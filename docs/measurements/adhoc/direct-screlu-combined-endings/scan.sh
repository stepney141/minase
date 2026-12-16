#!/usr/bin/bash
set -euo pipefail
src=$(realpath "$1")
short=$(realpath "$2")
mate=$(realpath "$3")
d=$(realpath "$4")
name=$5
test ! -e "$d/$name"
mkdir "$d/$name"
dir="$d/$name"
m=$src/direct-screlu-checking-wins
module=$src/direct-screlu-resignation/replay.py
net=data/direct-screlu-evaluation/d7a1edb63e8acab062eb24cc52fb137a610ffc8a94243c7a75f42c89e13f5451.bin
bin=target/match-cache/e057548780ba86738fd1c25bcd67ab24b49b7430/minase
echo "7c96519496e3dcb0e87c269a28eed76d7557aac361a9f237085c9eae6373f24d  $bin" | sha256sum -c
case "$(jq -er '.rules_source' "data/matches/$name/manifest.json")" in
  lishogi)
    solver=$mate/target/release/checking
    confirm=$m/verify.py
    tail=$short/target/release/tail
    ;;
  JCSA)
    solver=$mate/jcsa/target/release/checking
    module=$mate/jcsa/replay.py
    confirm=$mate/jcsa/verify.py
    tail=$short/target/release/jtail
    ;;
  *) exit 1 ;;
esac
"$solver" 65536 "$name=1-200" >"$dir/checking.jsonl"
python3 -I "$confirm" "$module" "$bin" "$net" "$dir/checking.jsonl" 65536 >"$dir/checked.jsonl"
jq -r 'select(.unknown != {}) | "\(.run)=\(.pair)-\(.pair)"' "$dir/checking.jsonl" | sort -u >"$dir/uncertain.txt"
mapfile -t specs <"$dir/uncertain.txt"
(( ${#specs[@]} > 0 ))
"$solver" 1048576 "${specs[@]}" >"$dir/deep.jsonl"
python3 -I "$confirm" "$module" "$bin" "$net" "$dir/deep.jsonl" 1048576 >"$dir/confirmed.jsonl"
python3 -I "$src/direct-screlu-move-limit/compare.py" "$dir/checking.jsonl" "$dir/deep.jsonl" | tee "$dir/refined.json"
"$tail" 24 "$name=2" >"$dir/pilot.jsonl"
"$tail" 4096 "$name=200" >"$dir/other.jsonl"
python3 -I "$src/direct-screlu-short-wins/count.py" "$dir/other.jsonl" "$dir/pilot.jsonl" "$name=200" >"$dir/three.json"
jq -c '.overall' "$dir/three.json"
sha256sum "$dir"/{checking,checked,deep,confirmed,other}.jsonl "$dir"/three.json
