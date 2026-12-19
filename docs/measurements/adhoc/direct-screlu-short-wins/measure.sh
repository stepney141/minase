#!/usr/bin/bash
set -euo pipefail
src=$(dirname "$(realpath "$0")")
d=$(realpath "$1")
bin="$d"/target/release
engine=target/match-cache/e057548780ba86738fd1c25bcd67ab24b49b7430/minase
net=data/direct-screlu-evaluation/d7a1edb63e8acab062eb24cc52fb137a610ffc8a94243c7a75f42c89e13f5451.bin
specs=(
    direct-screlu-evaluation-corrected-ltc=164
    direct-screlu-evaluation-placement-corrected=200
    direct-screlu-corrected-vs-gen3-nodes20000=200
    direct-screlu-evaluation-vs-v260-stc=100
    direct-screlu-evaluation-corrected-vs-v260-stc=600
    direct-screlu-evaluation-placement-control=200
    direct-screlu-evaluation-placement-v260=200
    direct-screlu-evaluation-corrected-stc=154
    direct-screlu-evaluation-v260-stc=477
)
cutoffs=(
    direct-screlu-evaluation-corrected-vs-v260-stc=557
    direct-screlu-evaluation-placement-control=123
    direct-screlu-evaluation-v260-stc=54
    direct-screlu-evaluation-v260-stc=162
)
pilot=()
for x in "${specs[@]:0:7}"; do
    pilot+=("${x%=*}=2")
done
j=direct-screlu-evaluation-jcsa-stc

: > "$d"/empty
"$bin"/winners "${pilot[@]}" >"$d"/winners-pilot.jsonl
"$bin"/winners "${specs[@]}" >"$d"/winners.jsonl
python3 -I "$src"/winner_count.py "$d"/winners.jsonl "$d"/winners-pilot.jsonl "${specs[@]}" >"$d"/winning.json
python3 -I "$src"/verify_wins.py "$d"/winning.json "$engine" "$net"

"$bin"/tail 24 "${pilot[@]}" >"$d"/trial.jsonl
"$bin"/tail 4096 "${specs[@]}" >"$d"/full.jsonl
python3 -I "$src"/count.py "$d"/full.jsonl "$d"/trial.jsonl "${specs[@]}" >"$d"/result.json
"$bin"/cutoff 4096 "${cutoffs[@]}" >"$d"/cutoffs.jsonl
"$bin"/defend "$d"/result.json >"$d"/defense.jsonl
python3 -I "$src"/continue.py "$src"/../direct-screlu-human-games/measure.py "$engine" "$net" \
    "$d"/defense.jsonl >"$d"/continued.jsonl

"$bin"/jwinners "$j=2" >"$d"/jcsa/pilot-win.jsonl
"$bin"/jwinners "$j=200" >"$d"/jcsa/winners.jsonl
python3 -I "$src"/winner_count.py "$d"/jcsa/winners.jsonl "$d"/jcsa/pilot-win.jsonl "$j=200" >"$d"/jcsa/winning.json
"$bin"/jtail 4096 "$j=2" >"$d"/jcsa/pilot.jsonl
"$bin"/jtail 4096 "$j=200" >"$d"/jcsa/full.jsonl
head -4 "$d"/jcsa/full.jsonl | cmp - "$d"/jcsa/pilot.jsonl
python3 -I "$src"/count.py "$d"/jcsa/full.jsonl "$d"/empty "$j=200" >"$d"/jcsa/result.json
"$bin"/jdefend "$d"/jcsa/result.json >"$d"/jcsa/defense.jsonl
sed 's/RuleSet value lishogi/RuleSet value JCSA/g;s/L1,L2,P0,P3,R1,E1,E3/L0,P0,R1,E0/g' \
    "$src"/../direct-screlu-human-games/measure.py >"$d"/jcsa/measure.py
sed 's/L1,L2,P0,P3,R1,E1,E3/L0,P0,R1,E0/g' "$src"/continue.py >"$d"/jcsa/continue.py
python3 -I "$d"/jcsa/continue.py "$d"/jcsa/measure.py "$engine" "$net" \
    "$d"/jcsa/defense.jsonl >"$d"/jcsa/continued.jsonl
python3 -I "$src"/summary.py "$d" >"$d"/summary.json
cat "$d"/summary.json
sha256sum "$d"/{full,winners,cutoffs,defense,continued}.jsonl "$d"/jcsa/{full,winners,defense,continued}.jsonl "$d"/summary.json
jq -c '.overall,.ending' "$d"/{,jcsa/}result.json
jq -c '.overall,.missed_wins' "$d"/{,jcsa/}winning.json
