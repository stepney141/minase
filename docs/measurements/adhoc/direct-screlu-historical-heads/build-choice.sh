#!/usr/bin/bash
set -euo pipefail
d=$(realpath "$1")
o="$d/october"
p="$d/score"
target="$o/crates/minase/src/eval/nnue/mod.rs"
saved="$d/original.rs"
git show bfdb9f4eedffb36a84e1fdeaeccd43756a8b697e:crates/minase/src/eval/nnue/mod.rs >"$saved"
cmp "$target" "$saved"
trap 'cp "$saved" "$target"' EXIT
cp "$(dirname "$0")/choice.rs" "$p/choice.rs"
cat >>"$p/Cargo.toml" <<'EOF'

[[bin]]
name = "choice"
path = "choice.rs"

[features]
invariants = ["minase/invariants"]
EOF

for spec in d0b:DirectScrelu d2:DirectScreluPhase2 s1:ScreluHidden16 s2:ScreluHidden16Phase2; do
    head=${spec#*:}
    label=${spec%:*}
    sed -e "s/^use head::{DirectScrelu, Head};/use head::{$head, Head};/" \
        -e "s/^pub type ActiveHead = DirectScrelu;/pub type ActiveHead = $head;/" \
        "$saved" >"$target"
    grep -Fx "pub type ActiveHead = $head;" "$target"
    for mode in regular checked; do
        features=()
        if [[ "$mode" == checked ]]; then
            features=(--features invariants)
        fi
        cargo build --bin choice --offline --locked -j1 --release --manifest-path "$p/Cargo.toml" "${features[@]}"
        cp "$p/target/release/choice" "$d/$label-$mode"
    done
done
