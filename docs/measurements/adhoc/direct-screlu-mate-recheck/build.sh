#!/usr/bin/bash
set -euo pipefail
orig=$(realpath "$1")
work=$(realpath "$2")
dest=$(realpath "$3")
test ! -e "$dest/Cargo.toml"
test ! -e "$dest/checking.rs"
# Use the same game replay under each set of rules and the current solver's full depth.
sed -e "s|path = \".*/crates/|path = \"$work/crates/|" \
    -e 's/"winning"/"jcsa"/' -e 's/"winning.rs"/"jcsa.rs"/' \
    "$orig/Cargo.toml" >"$dest/Cargo.toml"
test "$(grep -Fc "$work/crates/" "$dest/Cargo.toml")" = 2
sed -e 's/NonZeroU32::new(256)/NonZeroU32::new(minase::search::mate::MAX_PLY)/' \
    -e '/let mut found = Vec::new();/a\    let mut open = Vec::new();' \
    -e '/MateStatus::Unknown => {/a\                    open.push(json!([i+1,format!("{:?}",answer.reason().unwrap())]));' \
    -e '/MateStatus::Mate => {/a\                    assert_eq!(answer.upper_bound_moves(), Some(answer.moves()));\n                    assert_eq!(answer.upper_bound(), Some(answer.moves().len() as u32));' \
    -e 's/"unknown":unknown/"open":open,"unknown":unknown/' \
    "$orig/checking.rs" >"$dest/checking.rs"
grep -q 'minase::search::mate::MAX_PLY' "$dest/checking.rs"
grep -q 'assert_eq!(answer.upper_bound_moves()' "$dest/checking.rs"
sed -e 's/Rules::LISHOGI/Rules::JCSA/g' \
    -e 's/"L1", "L2", "P0", "P3", "R1", "E1", "E3"/"L0", "P0", "R1", "E0"/' \
    "$dest/checking.rs" >"$dest/jcsa.rs"
CARGO_BUILD_JOBS=1 cargo build --offline --release --bins --manifest-path "$dest/Cargo.toml"
sha256sum "$dest/target/release/"{checking,jcsa}
