#!/usr/bin/bash
set -euo pipefail
d=$(realpath "$1")
src=$(dirname "$(realpath "$0")")
previous=$src/../direct-screlu-resignation
proof=$src/../direct-screlu-checking-wins
more=$src/../direct-screlu-move-limit
run=direct-screlu-combined-vs-v350-stc
pair=data/matches/$run/pairs/00000000000000000018.json
a=target/match-cache/9275575114332847564f57fbd2fe643dfe6b61b5/minase
b=target/match-cache/6ba7768bb61be2efd4833bc8707cde1baa047abe/minase
direct=$(jq -er '.candidate.options[0][1]' data/matches/"$run"/manifest.json)
gen3=$(jq -er '.baseline.options[0][1]' data/matches/"$run"/manifest.json)

python3 -I "$src/first.py" "$previous" direct-screlu-search-coefficients-stc 151 >"$d/c1.json"
python3 -I "$src/first.py" "$previous" direct-screlu-search-coefficients-ltc 139 >"$d/c2.json"
python3 -I "$src/first.py" "$previous" "$run" 200 >"$d/d24.json"
jq -c '[.run,.counts,.exceptions]' "$d"/{c1,c2,d24}.json
python3 -I "$src/confirm.py" "$previous" "$run" 18 2 657 >"$d/defenses.jsonl"
jq -se '.[1].moves == [.[2:][].move] and all(.[2:][]; .final|contains("status win white "))' "$d/defenses.jsonl"
python3 -I "$more/confirm.py" "$previous/replay.py" "$proof" "$a" "$direct" "$run" 18 2 658 3l2l 2h2l 2h5k >"$d/choices.jsonl"
jq -c '[.move,.status,.defenses["6i5j"]]' "$d/choices.jsonl"

for h in 657 658; do
    python3 -I "$more/effort.py" "$previous/replay.py" "$a" "$direct" "$pair" 2 "$h" 2000000 >"$d/a-$h.json"
    python3 -I "$more/effort.py" "$previous/replay.py" "$b" "$gen3" "$pair" 2 "$h" 2000000 >"$d/b-$h.json"
done
python3 -I "$src/warm.py" "$previous" "$run" 18 2 658 0 1 2 4 8 16 32 64 128 all >"$d/warm.jsonl"
cmp <(jq -c .depths "$d/a-658.json") <(jq -c 'select(.n==0)|.depths' "$d/warm.jsonl")
for n in 4 16; do
    file="$d/tables-$n.jsonl"
    python3 -I "$src/tables.py" "$previous" "$run" 18 2 658 "$n" >"$file"
    cmp <(jq -c 'select(.keep=="both")|.depths' "$file") <(jq --argjson n "$n" -c 'select(.n==$n)|.depths' "$d/warm.jsonl")
    cmp <(jq -c 'select(.keep=="empty")|.depths' "$file") <(jq -c .depths "$d/a-658.json")
    jq -c '[.keep,.n,.depths[13],([.depths[]|select(.[1]=="mate" and (.[2]|tonumber)>0)][0]|.[:4])]' "$file"
done
