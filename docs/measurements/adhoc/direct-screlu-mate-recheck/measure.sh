#!/usr/bin/bash
set -euo pipefail
base=$(realpath "$1")
old=$(realpath "$2")
engine=$(realpath "$3")/target/release/minase
dest=$(realpath "$4")
net=$(realpath "$5")
rules=$6
before=$(realpath "$7")
out=$dest/$8
mkdir "$out"
case "$rules" in
    lishogi)
        probe=$dest/target/release/checking
        verify=$base/direct-screlu-checking-wins/verify.py
        module=$base/direct-screlu-resignation/replay.py
        ;;
    JCSA)
        probe=$dest/target/release/jcsa
        verify=$old/jcsa/verify.py
        module=$old/jcsa/replay.py
        ;;
    *) exit 1 ;;
esac
jq -rs 'group_by(.run)[] | "\(.[0].run)=1-\(map(.pair)|max)"' "$before" >"$out/ranges.txt"
mapfile -t games <"$out/ranges.txt"
(( ${#games[@]} > 0 ))
"$probe" 65536 "${games[@]}" >"$out/first.jsonl"
python3 -I "$verify" "$module" "$engine" "$net" "$out/first.jsonl" 65536 >"$out/first-verified.jsonl"
jq -r 'select(.open!=[])|"\(.run)=\(.pair)-\(.pair)"' "$out/first.jsonl" | sort -u >"$out/unknown.txt"
mapfile -t pairs <"$out/unknown.txt"
(( ${#pairs[@]} > 0 ))
"$probe" 1048576 "${pairs[@]}" >"$out/again.jsonl"
python3 -I "$verify" "$module" "$engine" "$net" "$out/again.jsonl" 1048576 >"$out/again-verified.jsonl"
python3 -I "$base/direct-screlu-move-limit/compare.py" "$out/first.jsonl" "$out/again.jsonl" >"$out/changed.json"
python3 -I "$(dirname "$0")/compare.py" "$base" "$before" "$out" |tee "$out/summary.json"
sha256sum "$out"/*.jsonl
