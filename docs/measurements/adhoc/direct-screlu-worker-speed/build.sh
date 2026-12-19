#!/usr/bin/bash
set -euo pipefail
src=$(dirname "$0")
d=$(realpath "$1")
script=$src/../direct-screlu-bench-rules/verify.py
file=crates/minase/src/diagnostics/bench.rs
candidate=9275575114332847564f57fbd2fe643dfe6b61b5
baseline=6ba7768bb61be2efd4833bc8707cde1baa047abe
direct=/home/stepney141/board-games/minase/data/direct-screlu-evaluation/d7a1edb63e8acab062eb24cc52fb137a610ffc8a94243c7a75f42c89e13f5451.bin
gen3=/mnt/synology_nas/minase/nnue/nets/415020879b9086772acb168397dfa406a1432350c151f87b635b3f271153d1a9.bin
for label in candidate baseline; do
    ref=${!label}
    place=$d/$label
    mkdir "$place"
    git archive "$ref" .cargo Cargo.toml Cargo.lock crates | tar -xf - -C "$place"
    (
        cd "$place"
        test "$(grep -c 'let rules = Rules::JCSA;' "$file")" = 1
        sed -i 's/let rules = Rules::JCSA;/let rules = Rules::LISHOGI;/' "$file"
        CARGO_BUILD_JOBS=1 cargo build --release --locked --offline -p minase --bin minase
    )
    sed 's/let rules = Rules::LISHOGI;/let rules = Rules::JCSA;/' "$place/$file" | cmp - <(git show "$ref:$file")
    sha256sum "target/match-cache/$ref/minase" "$place/target/release/minase"
done
cmp "$d/candidate/$file" "$d/baseline/$file"
args=("$script" "$d/candidate/$file"
      "target/match-cache/$candidate/minase" "$d/candidate/target/release/minase" "$direct"
      "target/match-cache/$baseline/minase" "$d/baseline/target/release/minase" "$gen3")
for depth in 5 15;do
    python3 -I "$src/reference.py" "${args[@]}" "$depth" >"$d/depth-$depth.jsonl"
done
sha256sum "$d"/depth-*.jsonl
