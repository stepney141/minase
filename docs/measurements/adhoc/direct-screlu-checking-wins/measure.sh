#!/usr/bin/bash
set -euo pipefail
src=$(dirname "$(realpath "$0")")
d=$(realpath "$1")
short=$(realpath "$2")
tuning=$(realpath "$3")/engine/target/release/minase
module="$src"/../direct-screlu-resignation/replay.py
bin=target/match-cache/e057548780ba86738fd1c25bcd67ab24b49b7430/minase
net=data/direct-screlu-evaluation/d7a1edb63e8acab062eb24cc52fb137a610ffc8a94243c7a75f42c89e13f5451.bin
echo "7c96519496e3dcb0e87c269a28eed76d7557aac361a9f237085c9eae6373f24d  $bin" | sha256sum -c
specs=(
    direct-screlu-evaluation-corrected-ltc=1-164
    direct-screlu-evaluation-placement-corrected=1-200
    direct-screlu-corrected-vs-gen3-nodes20000=1-200
    direct-screlu-evaluation-vs-v260-stc=1-100
    direct-screlu-evaluation-corrected-vs-v260-stc=1-600
    direct-screlu-evaluation-placement-control=1-200
    direct-screlu-evaluation-placement-v260=1-200
    direct-screlu-evaluation-corrected-stc=1-154
    direct-screlu-evaluation-v260-stc=1-477
)
"$d"/target/release/checking 4096 "${specs[@]}" >"$d"/full.jsonl
"$d"/target/release/checking 65536 "${specs[@]}" >"$d"/all65536.jsonl
"$d"/target/release/winning 4096 "${specs[@]}" >"$d"/winners.jsonl

verify() {
    local rows=$1 limit=$2 name=$3
    python3 -I "$src/verify.py" "$module" "$bin" "$net" "$d/$rows.jsonl" "$limit" >"$d/$name.jsonl"
    python3 -I "$src/verify.py" "$module" "$tuning" "$net" "$d/$rows.jsonl" "$limit" >"$d/$name-new.jsonl"
    for tag in "$name" "$name-new"; do
        jq -c '[.run,.pair,.game,.hand,.actual,.proved,.shortest.status,(.shortest.shortest|split(" ")|.[3:5]),.after]' "$d/$tag.jsonl" >"$d/$tag.txt"
    done
    diff -u "$d/$name.txt" "$d/$name-new.txt"
    jq -s -c 'map(.shortest.shortest|split(" ")|.[5])|group_by(.)|map([.[0],length])' "$d/$name.jsonl"
    jq -s -c 'map(.shortest.shortest|split(" ")|.[5])|group_by(.)|map([.[0],length])' "$d/$name-new.jsonl"
}
mapfile -t cases < <(jq -r 'select(.found|length>0) | "\(.run)=\(.pair)-\(.pair)"' "$d"/all65536.jsonl)
test "${#cases[@]}" = 23
test "$(printf '%s\n' "${cases[@]}"|sort -u|wc -l)" = 23
"$d"/target/release/winning 65536 "${cases[@]}" >"$d"/paired.jsonl
test "$(wc -l <"$d"/paired.jsonl)" = 46
verify full 4096 verified
verify all65536 65536 verified-deep
mapfile -t traces < <(jq -r 'select(.found|length>0) |[.run,.pair,.game,.found[0].hand,15]|join(":")' "$d"/all65536.jsonl)
test "${#traces[@]}" = 23
python3 -I "$src/follow.py" "$module" "$src/verify.py" "$bin" "$net" "${traces[@]}" >"$d"/follow-deep.jsonl
python3 -I "$src/clarify.py" "$module" "$src/verify.py" "$bin" "$net" "$d" >"$d/clarify.jsonl"
python3 -I "$src/focus.py" "$module" "$src/verify.py" "$bin" "$net" \
    direct-screlu-evaluation-placement-corrected 80 1 719 >"$d"/focus.jsonl
python3 -I "$src/normal.py" "$module" "$bin" "$d"/verified-deep.jsonl >"$d"/normal.jsonl
python3 -I "$src/summary.py" "$short"/full.jsonl "$d"/{full,all65536,winners,verified,verified-deep,paired}.jsonl >"$d"/summary.json
sed 's/RuleSet value lishogi/RuleSet value JCSA/g' "$module" >"$d"/jreplay.py
sed 's/L1,L2,P0,P3,R1,E1,E3/L0,P0,R1,E0/g' "$src"/verify.py >"$d"/jverify.py
python3 -I "$src"/defenses.py "$d"/jreplay.py "$d"/jverify.py "$bin" "$net" "$short"/jcsa/defense.jsonl 65536 >"$d"/jcsa.jsonl
python3 -I "$src"/defenses.py "$module" "$src"/verify.py "$bin" "$net" "$short"/defense.jsonl 65536 >"$d"/defenses.jsonl
sha256sum "$d"/{defenses,jcsa}.jsonl
jq -c '.total' "$d"/summary.json
jq -s -c 'group_by([.run,.pair,.game])|map([.[0].pair,length,.[-1].status])' "$d"/follow-deep.jsonl
jq -c '[.pair,.hand,.status,.visits,.shortest]' "$d"/clarify.jsonl
head -1 "$d"/focus.jsonl | jq -c '[.played,.reply,.defenses[.reply],(.defenses|map(.status)|group_by(.)|map([.[0],length]))]'
sha256sum "$d"/{full,all65536,winners,verified,verified-deep,paired,follow-deep,clarify,focus,normal}.jsonl "$d"/summary.json
