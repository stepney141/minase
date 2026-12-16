#!/usr/bin/bash
set -euo pipefail
d=$(realpath "$1")
work=$PWD/data/worktrees/direct-screlu-search-coefficients
src=$work/docs/measurements/adhoc/immediate-wins-under-the-bare-king-rule
cp "$src/endings.rs" "$d/lishogi.rs"
sed 's/"L1,L2,P0,P3,R1,E1,E3"/"L0,P0,R1,E0"/' "$src/endings.rs" >"$d/jcsa.rs"
test "$(grep -c 'assert_eq!(codes, "L0,P0,R1,E0");' "$d/jcsa.rs")" = 1
cat >"$d"/Cargo.toml <<EOF
[package]
name = "immediate"
version = "0.1.0"
edition = "2024"

[[bin]]
name = "lishogi"
path = "lishogi.rs"

[[bin]]
name = "jcsa"
path = "jcsa.rs"

[dependencies]
minase-core = { path = "$work/crates/minase-core" }
serde_json = "=1.0.157"
[workspace]
EOF
cargo build --offline --release --manifest-path "$d/Cargo.toml"
