#!/usr/bin/bash
set -euo pipefail
src=$(dirname "$(realpath "$0")")
d=$(realpath "$1")
ver=$(realpath "$2")/source/target/release/minase
module="$src"/../direct-screlu-resignation/replay.py
bin=target/match-cache/e057548780ba86738fd1c25bcd67ab24b49b7430/minase
a=target/match-cache/c4dda0b3881d2a7209dc012a8327ee20cb7dd662/minase
b=target/match-cache/9275575114332847564f57fbd2fe643dfe6b61b5/minase
prior=/mnt/synology_nas/minase/nnue/nets/415020879b9086772acb168397dfa406a1432350c151f87b635b3f271153d1a9.bin
current=data/direct-screlu-evaluation/d7a1edb63e8acab062eb24cc52fb137a610ffc8a94243c7a75f42c89e13f5451.bin

for file in "$prior" "$current"; do
    hash=$(basename "$file" .bin)
    echo "$hash  $file" | sha256sum -c
done
sha256sum "$bin" "$a" "$b" "$ver"

/usr/bin/bash "$src/jcsa.sh" "$d" "$module"
j=$d/jcsa
cmp "$j"/checked{4096,65536}.jsonl
for player in prior current; do
    python3 -I "$src"/focus.py "$j"/replay.py "$j"/verify.py "$bin" "${!player}" \
        direct-screlu-evaluation-jcsa-stc 167 1 569 >"$j/$player.jsonl"
    head -1 "$j/$player.jsonl" | jq -c '[.played,.reply,.defenses[.reply],(.defenses|map(.status)|group_by(.)|map([.[0],length]))]'
done
cmp <(head -1 "$j"/prior.jsonl) <(head -1 "$j"/current.jsonl)

python3 -I "$src"/clarify.py "$module" "$src"/verify.py "$ver" "$prior" "$d" >"$d"/clarify350.jsonl
python3 -I "$src"/revisit.py "$src" "$module" "$ver" "$prior" "$d" "$d"/clarify350.jsonl \
    256 32000000 >"$d"/visit32.jsonl
jq -c '[.pair,.hand,.status,.visits,.shortest]' "$d"/{clarify350,visit32}.jsonl
python3 -I "$src"/compare.py "$module" "$a" "$b" "$current" "$d" "$d"/coefficient.jsonl >"$d"/tactics.json
cat "$d"/tactics.json
sha256sum "$j"/{prior,current}.jsonl "$d"/{clarify350,visit32,coefficient}.jsonl "$d"/tactics.json
