#!/usr/bin/bash
set -euo pipefail

dest=$(realpath "$1")
data=$(realpath "$2")
rev=bfdb9f4eedffb36a84e1fdeaeccd43756a8b697e
src="$dest/source"
mkdir "$src"
git archive "$rev" Cargo.toml Cargo.lock crates | tar -xf - -C "$src"
(
    cd "$data"
    sha256sum --check - <<'SHA'
046be0e6e21b42e491eec06689e80683daa9b1e2ff639b7af2cdaa0ced706e4d  d0b/nnue.bin
f09622328e0d4d2e5bd81d1a43f3201bbfb4589b81649d840d445982a5a75086  d2/nnue.bin
46d411cc9bf3f7a81a833443635d086827cde81d3dddcb44f842e9ebfb3b50bf  s1/nnue.bin
efbb09a3888ebe5513a569a00cf69ce1d87c4b7ee45d4da46100e43d8e4a60dc  s2/nnue.bin
SHA
)
selection=crates/minase/src/eval/nnue/mod.rs
original="$dest/original.rs"
git show "$rev:$selection" >"$original"
cmp "$src/$selection" "$original"
for spec in d0b:DirectScrelu d2:DirectScreluPhase2 s1:ScreluHidden16 s2:ScreluHidden16Phase2; do
    head=${spec#*:}
    label=${spec%:*}
    sed -e "s/^use head::{DirectScrelu, Head};/use head::{$head, Head};/" \
        -e "s/^pub type ActiveHead = DirectScrelu;/pub type ActiveHead = $head;/" \
        "$original" >"$src/$selection"
    grep -Fx "pub type ActiveHead = $head;" "$src/$selection"
    cp "$data/$label/nnue.bin" "$src/crates/minase/nets/nnue.bin"
    cargo build --release --locked --offline --bin minase -j1 --manifest-path "$src/Cargo.toml"
    cp "$src/target/release/minase" "$dest/$label"
    echo "usi" | "$dest/$label" --protocol usi --rules lishogi | grep -Fx usiok
done
(cd "$dest"; sha256sum d0b d2 s1 s2)
