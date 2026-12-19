#!/usr/bin/env bash
set -euo pipefail

if (( $# != 5 )); then
    printf 'Usage: %s <repo> <measurement-data> <problems.csv> <eval-file> <new-output-directory>\n' "$0" >&2
    exit 2
fi
repo=$(realpath "$1")
data=$(realpath "$2")
problems=$(realpath "$3")
eval_file=$(realpath "$4")
output=$(realpath -m "$5")
scripts=$(cd -- "$(dirname -- "$0")" && pwd)
base=5eb21c60aa3586a469e6a5145c8b42043c5b39aa
work=$(mktemp -d "$data/out/phase5-profile.XXXXXX")
mkdir -- "$output"
mkdir -- "$work/source"
git -C "$repo" archive "$base" | tar -x -C "$work/source"

cd -- "$work/source"
flags=$'-C\x1ftarget-cpu=native\x1f-C\x1fllvm-args=-inline-threshold=1000\x1f-C\x1fforce-frame-pointers=yes'
compute taskset -c 6,7 env CARGO_PROFILE_RELEASE_DEBUG=true \
    CARGO_ENCODED_RUSTFLAGS="$flags" CARGO_TARGET_DIR="$work/target-fp" \
    cargo build --release -j 2 -p minase --bin minase
cp -- "$work/target-fp/release/minase" "$work/minase-fp"
patch --batch --fuzz=0 -p1 < "$scripts/diagnostics.patch"
compute taskset -c 6,7 env CARGO_PROFILE_RELEASE_DEBUG=true CARGO_TARGET_DIR="$work/target-counts" \
    cargo build --release -j 2 -p minase --bin minase
cp -- "$work/target-counts/release/minase" "$work/minase-counts"

common=(--inputs "$data/inputs" --problems "$problems" --eval-file "$eval_file" --raw "$work" --output "$output")
compute taskset -c 6 python3 "$scripts/profile.py" base --engine "$data/bin/minase-base" "${common[@]}" --cases a
compute taskset -c 6 python3 "$scripts/profile.py" perf --engine "$work/minase-fp" "${common[@]}"
compute taskset -c 7 python3 "$scripts/profile.py" counts --engine "$work/minase-counts" "${common[@]}"
compute taskset -c 7 python3 "$scripts/summarize.py" profiles --raw "$work" --output "$output" \
    --engine "$work/minase-fp" a b sm48 kh37 kh31 kh26 kh62
taskset -c 7 python3 "$scripts/summarize.py" join --output "$output"
taskset -c 7 python3 "$scripts/compare.py" "$output" > "$output/comparison.txt"
