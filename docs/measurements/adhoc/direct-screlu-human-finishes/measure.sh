#!/usr/bin/env bash
# Run from the primary checkout. The three directories contain the outputs of the linked studies.
set -euo pipefail
h=$1
hs=$2
unc=$3
d=$4
src=$(cd "$(dirname "$0")" && pwd)
work=$PWD/data/worktrees/direct-screlu-evaluation
act=$src/../direct-screlu-search-activation/activation.py
base=target/match-cache/e057548780ba86738fd1c25bcd67ab24b49b7430/minase
tuning=$hs/engine/target/release/minase
net=$PWD/data/direct-screlu-evaluation/d7a1edb63e8acab062eb24cc52fb137a610ffc8a94243c7a75f42c89e13f5451.bin
gen3=/mnt/synology_nas/minase/nnue/nets/415020879b9086772acb168397dfa406a1432350c151f87b635b3f271153d1a9.bin
before=$unc/nets/d45c5cb256bf20f9aa9c5357154eed5296e88c820f2f96edd00423cfdb505264.bin
echo "7c96519496e3dcb0e87c269a28eed76d7557aac361a9f237085c9eae6373f24d  $base" | sha256sum -c
for f in "$net" "$gen3" "$before"; do echo "$(basename "$f" .bin)  $f" | sha256sum -c; done
cp "$src"/tactics.rs "$d/"
(cd "$d" && git apply "$src/seven.patch" && mv tactics.rs seven.rs)
cp "$src"/tactics.rs "$d/"
cat > "$d"/Cargo.toml <<EOF
[package]
name = "finish"
version = "0.1.0"
edition = "2024"
[[bin]]
name = "tactics"
path = "tactics.rs"
[[bin]]
name = "seven"
path = "seven.rs"
[dependencies]
minase-core = { path = "$work/crates/minase-core" }
serde_json = "=1.0.140"
[workspace]
EOF
cargo build --offline --release --manifest-path "$d/Cargo.toml"
bin=$d/target/release
python3 -I "$src/select_finishes.py" data/lishogi/games.ndjson "$h/selected.jsonl" "$h/target/release/replay" > "$d/finishes.jsonl"
python3 -I "$src/terminal.py" "$d/finishes.jsonl" "$base" "$net"
"$bin/tactics" < "$h/selected.jsonl" > "$d/tactics.jsonl"
"$bin/tactics" < "$d/finishes.jsonl" > "$d/classified.jsonl"

search_positions() {
    local file=$1 n=$2 suffix=$3 key
    local -a args
    for key in gen3 direct trial before; do
        args=("$base" "$d/$file" "$net" "$d/$key$suffix.jsonl" "$n")
        case "$key" in
            gen3) args[2]=$gen3 ;;
            direct) ;;
            trial) args[0]=$tuning; args+=("$act") ;;
            before) args[2]=$before ;;
            *) exit 1 ;;
        esac
        python3 -I "$hs/measure.py" "${args[@]}"
    done
}
search_positions finishes.jsonl 20000 ""
python3 -I "$src/report.py" "$h" "$hs" "$d" "$unc/$(basename "$before" .bin).jsonl" > "$d/result.json"
python3 -I "$src/later.py" "$d" > "$d/picks.jsonl"
"$bin/seven" < "$d/picks.jsonl" > "$d/seven.jsonl"
search_positions picks.jsonl 80000 "-deep"
python3 -I "$src/again.py" "$d"
jq -c '.middle.stages, .end.stages' "$d/result.json"
jq -s 'map(. as $r | .actors | keys[] as $k | [$k,$r.five,$r.seven]) | group_by(.) | map([.[0],length])' "$d/seven.jsonl"
sha256sum "$d"/{finishes,tactics,classified,picks,seven}.jsonl "$d/result.json"
python3 -I "$src/replies.py" "$d" "$src/../direct-screlu-resignation/replay.py" \
    "$src/../direct-screlu-checking-wins/verify.py" "$base" "$net" 65536 >"$d/replies.jsonl"
python3 -I "$src/playout.py" "$d" "$src/../direct-screlu-human-games/measure.py" \
    "$src/../direct-screlu-short-wins/continue.py" "$base" "$net" >"$d/outcomes.jsonl"
jq -s -c '[length,(map(.game)|unique|length),(group_by(.status)|map([.[0].status,length,(map(.choices|map(length)|add)|add)]))]' "$d/picks.jsonl"
jq -s -c 'map(.replies[]|.status)|group_by(.)|map([.[0],length])' "$d/replies.jsonl"
jq -c '[.game,.stage,.move,.nodes,.plies,.winner,.end]' "$d/outcomes.jsonl"
sha256sum "$d"/{replies,outcomes}.jsonl
