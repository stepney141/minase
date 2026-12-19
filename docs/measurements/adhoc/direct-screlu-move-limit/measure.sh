#!/usr/bin/bash
set -euo pipefail
src=$(dirname "$(realpath "$0")")
short=$(realpath "$1")/target/release/cutoff
d=$(realpath "$2")
module=$src/../direct-screlu-human-games/measure.py
net=data/direct-screlu-evaluation/d7a1edb63e8acab062eb24cc52fb137a610ffc8a94243c7a75f42c89e13f5451.bin
for name in runs short long; do
    dest=$d/$name
    python3 -I "$src/select.py" "$src/$name.tsv" >"$dest.ranges"
    jq -r '.name as $run | .skipped[] | "\($run)=\(.[0])"' "$dest.ranges" >"$dest.ids"
    mapfile -t specs <"$dest.ids"
    "$short" 4096 "${specs[@]}" >"$dest.games"
    python3 -I "$src/count.py" "$dest.ranges" "$dest.games" >"$dest.results"
    jq -c '.runs, .totals' "$dest.results"
    if [[ "$name" != runs ]]; then
        python3 -I "$src/check.py" "$module" "$net" "$dest.games" "$dest.checks"
        jq -c 'select(.checks != []) | [.pair,.game,.hand,.actor,.active,.played,.win,.checks]' "$dest.checks"
    fi
done
