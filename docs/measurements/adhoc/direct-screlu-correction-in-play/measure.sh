#!/usr/bin/bash
set -euo pipefail
src=$(dirname "$(realpath "$0")")
d=$1
base=$(realpath "$src/../..")
engine=target/match-cache/9275575114332847564f57fbd2fe643dfe6b61b5/minase
echo "ec9183f1bffe0bfc872e97caa071c3b171fd58c3be8916cdc26ea649f56e9c5d  $engine" | sha256sum -c
group() {
    local id=$1
    shift
    local name files=()
    for name in "$@"; do
        python3 -I "$src/positions.py" "$base" "$engine" data/direct-screlu-evaluation "$name" 200 >"$d/$name.jsonl"
        files+=("$d/$name.jsonl")
    done
    python3 -I "$src/differences.py" "${files[@]}" >"$d/$id.jsonl"
    python3 -I "$src/results.py" "${files[@]}" >"$d/$id-outcomes.jsonl"
}

group openings-4 \
    direct-screlu-evaluation-placement-control \
    direct-screlu-evaluation-placement-corrected \
    direct-screlu-uncorrected-vs-gen3 \
    direct-screlu-corrected-vs-uncorrected \
    direct-screlu-except-pawns-vs-corrected
group openings-16 \
    direct-screlu-combined-vs-v350-stc \
    direct-screlu-combined-coefficients-fixed-stc \
    direct-screlu-combined-coefficients-gen3-stc \
    direct-screlu-combined-nets-fixed-stc \
    direct-screlu-combined-except-pawns-fixed-stc \
    direct-screlu-combined-corrected-vs-uncorrected-fixed-stc \
    direct-screlu-baseline-nets-fixed-stc
group openings-17 \
    direct-screlu-combined-vs-v350-ltc